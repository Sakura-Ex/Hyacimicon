//! 151304, PointB1..3, Rank01..06. Counters belong to one combatant.
use super::*;
use crate::characters::elation::runtime::{registration::*, Context, Panel, Values};
use crate::characters::elation::runtime::{Counters, Flag, ResourceId};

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

const KEYS: [&str; 6] = {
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

/// 时刻外待施放次数。场景效果可以写入小数，扣次后最低为零。
#[derive(Clone, Default)]
struct PendingCasts(f64);

impl PendingCasts {
    fn consume(&mut self) {
        self.0 = (self.0 - 1.).max(0.);
    }
}

/// 热度、已消耗热度、施放次数和旧梦次数连续存放。待施放与时刻内强化资格独立变化。
#[derive(Clone, Default)]
pub(crate) struct WaveState {
    resources: [f64; 4],
    pending: PendingCasts,
    ready: Flag,
}

impl WaveState {
    pub(in crate::characters::elation) const KEYS: &'static [&'static str] = &KEYS;

    pub(in crate::characters::elation) fn get(&self, id: ResourceId) -> &f64 {
        match id {
            PENDING => &self.pending.0,
            READY => self.ready.value(),
            _ => &self.resources[id.index()],
        }
    }

    pub(in crate::characters::elation) fn set(&mut self, id: ResourceId, value: f64) {
        match id {
            PENDING => self.pending = PendingCasts(value),
            READY => self.ready = Flag::from_value(value),
            _ => self.resources[id.index()] = value,
        }
    }

    fn read(values: &dyn Values) -> &Self {
        let Some(Counters::Wave(state)) = values.counters() else {
            unreachable!("bound wave state")
        };
        state
    }

    fn edit(ctx: &mut dyn Context) -> &mut Self {
        let Counters::Wave(state) = ctx.counters_mut() else {
            unreachable!("bound wave state")
        };
        state
    }

    fn gain_heat(&mut self, kit: AventurineSp, amount: f64) {
        let before = self.resources[HEAT.index()];
        let after = (before + amount).min(kit.cap());
        self.resources[HEAT.index()] = after;
        self.pending.0 = self.pending.0 + kit.thresholds(after) - kit.thresholds(before);
    }

    fn all_in(&mut self, consume: bool) {
        self.resources[SPENT.index()] = self.resources[HEAT.index()];
        if consume {
            self.resources[HEAT.index()] = 0.;
            self.ready = Flag::Off;
        }
    }
}

impl AventurineSp {
    fn dream(self, c: &mut dyn Context, reward: &mut Reward) {
        let state = WaveState::edit(c);
        if self.dream && state.resources[USED.index()] < 6. {
            state.resources[USED.index()] += 1.;
            state.gain_heat(self, 2.);
            reward.crit = true;
        }
    }

    pub(crate) fn elation_rules(self) -> ElationSkillRules {
        ElationSkillRules {
            extra_banger_turns: 1,
            borrow: if self.war { 1. } else { 0. },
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
            Rule::Pending(|v| WaveState::read(v).pending.0 > 0.),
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
            counters: Some(Counters::Wave(WaveState::default())),
            rules,
        }
    }
}
impl Bonus for AventurineSp {
    fn bonus(&self, stat: Attribute, p: Panel, _values: &dyn Values) -> f64 {
        match stat {
            Attribute::Elation => {
                let team = if self.war || p.front {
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
    fn handle(&self, ctx: &mut dyn Context, action: &str, Cast(kind): Cast) -> Result<(), String> {
        let moment = ctx.in_moment();
        self.cast(ctx, action, kind, moment);
        Ok(())
    }
}
impl OnAction<AttackEnd> for AventurineSp {
    fn handle(
        &self,
        ctx: &mut dyn Context,
        _: &str,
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
        action: &str,
        ActionEnd(kind): ActionEnd,
    ) -> Result<(), String> {
        let (own, front, moment) = (ctx.own(), ctx.front(), ctx.in_moment());
        self.finish(ctx, action, kind, own, front, moment)
            .apply(ctx)
    }
}
impl Replacement for AventurineSp {
    fn replacement(&self, action: &str, c: &dyn Values, in_moment: bool) -> Option<&'static str> {
        (action == ELATION
            && ((self.rank >= 6 && c.value(CASTS) >= 2.)
                || (in_moment && *WaveState::read(c).ready.value() > 0.)))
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
            WaveState::edit(c).gain_heat(self, amount);
            r.points += amount;
            if !self.war && (self.solo || promoted) {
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
        let state = WaveState::edit(c);
        if action == SKILL {
            state.resources[USED.index()] = 0.;
        }
        if kind == ActionKind::Elation && !in_moment {
            state.pending.consume();
        }
        if action == ALL_IN {
            state.all_in(in_moment || self.rank < 6);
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
                    WaveState::edit(c).gain_heat(self, 4.);
                    r.points = 4.;
                }
                ULT => {
                    WaveState::edit(c).gain_heat(self, 8.);
                    r.points = 6.;
                }
                TECH => {
                    WaveState::edit(c).gain_heat(self, 2.);
                    r.banger = 20.;
                }
                ELATION | ALL_IN => {
                    let state = WaveState::edit(c);
                    state.resources[CASTS.index()] += 1.;
                    state.resources[SPENT.index()] = 0.;
                    if !in_moment {
                        state.ready = Flag::On;
                    }
                    if self.rank >= 2 {
                        WaveState::edit(c).gain_heat(self, 4.);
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
