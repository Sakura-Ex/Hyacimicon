//! 151304, PointB1..3, Rank01..06. Counters belong to one combatant.
use super::*;

#[derive(Default)]
pub(crate) struct Reward {
    pub points: f64,
    pub banger: f64,
    pub speed: f64,
    crit: bool,
}
impl Reward {
    pub(crate) fn dream_effect(&self) -> Option<Effect> {
        self.crit.then(dream_buff)
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Promotion {
    pub active: bool,
    pub enhanced: bool,
}
impl Promotion {
    pub(crate) fn new(active: bool, enhanced: bool) -> Self {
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
pub(crate) struct Panel {
    pub own: bool,
    pub front: bool,
    pub speed: f64,
    pub base_speed: f64,
    pub promotion: Promotion,
}

pub(crate) enum Counter {
    Heat,
    Pending,
    Casts,
    Ready,
    Spent,
    Used,
}
impl Counter {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Heat => HEAT,
            Self::Pending => PENDING,
            Self::Casts => CASTS,
            Self::Ready => READY,
            Self::Spent => SPENT,
            Self::Used => USED,
        }
    }
}

/// 引擎绑定当前持有者。角色只能逐项访问自身登记的计数器。
pub(crate) trait Counters {
    fn get(&self, counter: Counter) -> f64;
    fn set(&mut self, counter: Counter, value: f64);

    fn heat(&mut self, kit: AventurineSp, amount: f64) {
        let before = self.get(Counter::Heat);
        let after = (before + amount).min(kit.cap());
        self.set(Counter::Heat, after);
        self.set(
            Counter::Pending,
            self.get(Counter::Pending) + kit.thresholds(after) - kit.thresholds(before),
        );
    }
    fn dream(&mut self, kit: AventurineSp, reward: &mut Reward) {
        if kit.dream && self.get(Counter::Used) < 6. {
            self.set(Counter::Used, self.get(Counter::Used) + 1.);
            self.heat(kit, 2.);
            reward.crit = true;
        }
    }

    fn pending_performance(&self) -> Option<&'static str> {
        (self.get(Counter::Pending) > 0.).then_some(ELATION)
    }
}

impl AventurineSp {
    pub(crate) fn elation_rules(self) -> ElationSkillRules {
        ElationSkillRules {
            extra_banger_turns: 1,
            borrow: if self.war { 1. } else { 0. },
            fixed_punchlines: 20.,
            merrymaking: if self.rank >= 6 { 0.25 } else { 0. },
            aha_speed_bonus: self.axis_speed,
        }
    }
    pub(crate) fn affects(stat: Attribute) -> bool {
        matches!(
            stat,
            Attribute::Speed
                | Attribute::Elation
                | Attribute::CritDamage
                | Attribute::ResistancePenetration
        )
    }
    pub(crate) fn bonus(self, stat: Attribute, p: Panel) -> f64 {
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
            Attribute::Speed if p.front && self.promotion(p.promotion.active) => {
                p.base_speed * p.promotion.values().0
            }
            _ => 0.,
        }
    }
    pub(crate) fn attack(
        self,
        c: &mut impl Counters,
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
            c.heat(self, amount);
            r.points += amount;
            if !self.war && (self.solo || promoted) {
                r.banger += 2.;
                r.speed = 25.;
                r.points += 1.;
            }
            if insert_hit {
                c.dream(self, &mut r);
            }
        }
        r
    }
    pub(crate) fn cast(
        self,
        c: &mut impl Counters,
        action: &str,
        kind: ActionKind,
        in_moment: bool,
    ) {
        if action == SKILL {
            c.set(Counter::Used, 0.);
        }
        if kind == ActionKind::Elation && !in_moment {
            c.set(Counter::Pending, (c.get(Counter::Pending) - 1.).max(0.));
        }
        if action == ALL_IN {
            c.set(Counter::Spent, c.get(Counter::Heat));
            if in_moment || self.rank < 6 {
                c.set(Counter::Heat, 0.);
                c.set(Counter::Ready, 0.);
            }
        }
    }
    pub(crate) fn finish(
        self,
        c: &mut impl Counters,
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
                    c.heat(self, 4.);
                    r.points = 4.;
                }
                ULT => {
                    c.heat(self, 8.);
                    r.points = 6.;
                }
                TECH => {
                    c.heat(self, 2.);
                    r.banger = 20.;
                }
                ELATION | ALL_IN => {
                    c.set(Counter::Casts, c.get(Counter::Casts) + 1.);
                    c.set(Counter::Spent, 0.);
                    if !in_moment {
                        c.set(Counter::Ready, 1.);
                    }
                    if self.rank >= 2 {
                        c.heat(self, 4.);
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
            c.dream(self, &mut r);
        }
        r
    }
    pub(crate) fn replacement(
        self,
        action: &str,
        c: &impl Counters,
        in_moment: bool,
    ) -> Option<&'static str> {
        (action == ELATION
            && ((self.rank >= 6 && c.get(Counter::Casts) >= 2.)
                || (in_moment && c.get(Counter::Ready) > 0.)))
            .then_some(ALL_IN)
    }
}
