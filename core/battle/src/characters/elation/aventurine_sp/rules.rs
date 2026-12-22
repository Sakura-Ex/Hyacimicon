//! 151304, PointB1..3, Rank01..06. Counters belong to one combatant.
use super::*;
#[expect(deprecated, reason = "砂金·戏浪沿用旧欢愉监听接口")]
use crate::characters::elation::runtime::{Context, Event, Panel, Performer, Values};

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
// 组装与建场按同一顺序登记。角色只通过槽位访问本人的计数。
const HEAT: usize = 0;
const PENDING: usize = 1;
const CASTS: usize = 2;
const READY: usize = 3;
const SPENT: usize = 4;
const USED: usize = 5;

const KEYS: [&str; 6] = {
    let mut keys = [""; 6];
    keys[HEAT] = "aventurine_sp/heat";
    keys[PENDING] = "aventurine_sp/pending";
    keys[CASTS] = "aventurine_sp/casts";
    keys[READY] = "aventurine_sp/ready";
    keys[SPENT] = "aventurine_sp/spent";
    keys[USED] = "aventurine_sp/old_dream";
    keys
};
pub(super) const SPENT_KEY: &str = KEYS[SPENT];

impl AventurineSp {
    fn heat(self, c: &mut dyn Context, amount: f64) {
        let before = c.value(HEAT);
        let after = (before + amount).min(self.cap());
        c.set_value(HEAT, after);
        c.set_value(
            PENDING,
            c.value(PENDING) + self.thresholds(after) - self.thresholds(before),
        );
    }

    fn dream(self, c: &mut dyn Context, reward: &mut Reward) {
        if self.dream && c.value(USED) < 6. {
            c.set_value(USED, c.value(USED) + 1.);
            self.heat(c, 2.);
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

#[expect(deprecated, reason = "砂金·戏浪保留既有欢愉监听实现")]
impl Performer for AventurineSp {
    fn base(&self) -> &'static str {
        ELATION
    }
    fn counters(&self) -> &'static [&'static str] {
        &KEYS
    }
    fn team_modifier(&self) -> Option<&'static Effect> {
        static DREAM: std::sync::LazyLock<Effect> =
            std::sync::LazyLock::new(|| apply(CRIT, Target::AllAllies));
        Some(&DREAM)
    }

    fn affects(&self, stat: Attribute) -> bool {
        matches!(
            stat,
            Attribute::Speed
                | Attribute::Elation
                | Attribute::CritDamage
                | Attribute::ResistancePenetration
        )
    }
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
    fn on_event(&self, ctx: &mut dyn Context, action: &str, event: Event) -> Result<(), String> {
        let own = ctx.own();
        let front = ctx.front();
        let reward = match event {
            Event::Cast(kind) => {
                let in_moment = ctx.in_moment();
                self.cast(ctx, action, kind, in_moment);
                return Ok(());
            }
            Event::AttackEnd { insert_hit } => {
                let promotion = Promotion::new(ctx.promoted(), ctx.enhanced());
                self.attack(ctx, own, front, promotion, insert_hit)
            }
            Event::ActionEnd(kind) => {
                let in_moment = ctx.in_moment();
                self.finish(ctx, action, kind, own, front, in_moment)
            }
        };
        reward.apply(ctx)
    }

    fn pending(&self, values: &dyn Values) -> bool {
        values.value(PENDING) > 0.
    }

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
            self.heat(c, amount);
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
        if action == SKILL {
            c.set_value(USED, 0.);
        }
        if kind == ActionKind::Elation && !in_moment {
            c.set_value(PENDING, (c.value(PENDING) - 1.).max(0.));
        }
        if action == ALL_IN {
            c.set_value(SPENT, c.value(HEAT));
            if in_moment || self.rank < 6 {
                c.set_value(HEAT, 0.);
                c.set_value(READY, 0.);
            }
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
                    self.heat(c, 4.);
                    r.points = 4.;
                }
                ULT => {
                    self.heat(c, 8.);
                    r.points = 6.;
                }
                TECH => {
                    self.heat(c, 2.);
                    r.banger = 20.;
                }
                ELATION | ALL_IN => {
                    c.set_value(CASTS, c.value(CASTS) + 1.);
                    c.set_value(SPENT, 0.);
                    if !in_moment {
                        c.set_value(READY, 1.);
                    }
                    if self.rank >= 2 {
                        self.heat(c, 4.);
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
