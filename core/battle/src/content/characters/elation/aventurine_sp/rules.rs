//! 151304, PointB1..3, Rank01..06. Counters belong to one combatant.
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

pub(super) const KEYS: [&str; 6] = {
    let mut keys = [""; 6];
    keys[HEAT.index()] = "aventurine_sp/heat";
    keys[PENDING.index()] = "aventurine_sp/pending";
    keys[CASTS.index()] = "aventurine_sp/casts";
    keys[READY.index()] = "aventurine_sp/ready";
    keys[SPENT.index()] = "aventurine_sp/spent";
    keys[USED.index()] = "aventurine_sp/old_dream";
    keys
};
pub(super) const SPENT_KEY: &str = KEYS[SPENT.index()];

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
            base: ELATION,
            counters: Some(Counters::new(&KEYS)),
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
        let moment = ctx.in_moment();
        self.cast(ctx, action, kind, moment);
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
        let (own, front, moment) = (ctx.own(), ctx.front(), ctx.in_moment());
        self.finish(ctx, action, kind, own, front, moment)
            .apply(ctx)
    }
}
impl Replacement for AventurineSp {
    fn replacement(&self, action: &str, c: &dyn Values, in_moment: bool) -> Option<&'static str> {
        (action == ELATION
            && ((self.rank >= 6 && c.value(CASTS) >= 2.) || (in_moment && c.value(READY) > 0.)))
            .then_some(ALL_IN)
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
    fn cast(self, c: &mut dyn Context, action: &str, kind: ActionKind, in_moment: bool) {
        let state = c.counters_mut();
        if action == SKILL {
            state[USED] = 0.;
        }
        if kind == ActionKind::Elation && !in_moment {
            // 场景效果可写入小数，扣次后最低为零。
            state[PENDING] = (state[PENDING] - 1.).max(0.);
        }
        if action == ALL_IN {
            Self::all_in(state, in_moment || self.rank < 6);
        }
    }
    fn finish(
        self,
        c: &mut dyn Context,
        action: &str,
        kind: ActionKind,
        own: bool,
        front: bool,
        in_moment: bool,
    ) -> Reward {
        let mut r = Reward::default();
        if own {
            match action {
                SKILL => {
                    self.gain_heat(c.counters_mut(), 4.);
                    r.points = 4.;
                }
                ULT => {
                    self.gain_heat(c.counters_mut(), 8.);
                    r.points = 6.;
                }
                TECH => {
                    self.gain_heat(c.counters_mut(), 2.);
                    r.banger = 20.;
                }
                ELATION | ALL_IN => {
                    let state = c.counters_mut();
                    state[CASTS] += 1.;
                    state[SPENT] = 0.;
                    if !in_moment {
                        state[READY] = 1.;
                    }
                    if self.rank >= 2 {
                        self.gain_heat(c.counters_mut(), 4.);
                    }
                }
                _ => {}
            }
        } else if front
            && matches!(
                kind,
                ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
            )
        {
            self.dream(c, &mut r);
        }
        r
    }
}
