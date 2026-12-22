//! 151304, PointB1..3, Rank01..06. Counters belong to one combatant.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Reward {
    pub points: f64,
    pub banger: f64,
    pub speed: f64,
    pub crit: bool,
}
#[derive(Clone, Copy)]
pub(crate) struct Promotion {
    pub active: bool,
    pub enhanced: bool,
}
impl Promotion {
    pub(crate) fn new(active: bool, star: Option<&AhaStar>) -> Self {
        Self {
            active,
            enhanced: star.is_some_and(|s| s.extended_manifold),
        }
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

pub(crate) struct Counters<'a>(pub &'a mut BTreeMap<String, f64>);
impl Counters<'_> {
    fn set(&mut self, key: &str, value: f64) {
        if let Some(v) = self.0.get_mut(key) {
            *v = value;
        }
    }
    fn get(&self, key: &str) -> f64 {
        self.0.get(key).copied().unwrap_or_default()
    }
    fn heat(&mut self, kit: AventurineSp, amount: f64) {
        let before = self.get(HEAT);
        let after = (before + amount).min(kit.cap());
        self.set(HEAT, after);
        self.set(
            PENDING,
            self.get(PENDING) + kit.thresholds(after) - kit.thresholds(before),
        );
    }
    fn dream(&mut self, kit: AventurineSp, reward: &mut Reward) {
        if kit.dream && self.get(USED) < 6. {
            self.set(USED, self.get(USED) + 1.);
            self.heat(kit, 2.);
            reward.crit = true;
        }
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
        mut c: Counters<'_>,
        peer: bool,
        p: Promotion,
        insert_hit: bool,
    ) -> Reward {
        let mut r = Reward {
            points: self.punchlines,
            banger: self.banger,
            ..Default::default()
        };
        if peer {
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
    pub(crate) fn cast(self, mut c: Counters<'_>, action: &Action, in_moment: bool) {
        if action.id == SKILL {
            c.set(USED, 0.);
        }
        if action.kind == ActionKind::Elation && !in_moment {
            c.set(PENDING, (c.get(PENDING) - 1.).max(0.));
        }
        if action.id == ALL_IN {
            c.set(SPENT, c.get(HEAT));
            if in_moment || self.rank < 6 {
                c.set(HEAT, 0.);
                c.set(READY, 0.);
            }
        }
    }
    pub(crate) fn finish(
        self,
        mut c: Counters<'_>,
        action: &Action,
        own: bool,
        front: bool,
        in_moment: bool,
    ) -> Reward {
        let mut r = Reward::default();
        if own {
            match action.id.as_str() {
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
                    c.set(CASTS, c.get(CASTS) + 1.);
                    c.set(SPENT, 0.);
                    if !in_moment {
                        c.set(READY, 1.);
                    }
                    if self.rank >= 2 {
                        c.heat(self, 4.);
                    }
                }
                _ => {}
            }
        } else if front
            && matches!(
                action.kind,
                ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
            )
        {
            c.dream(self, &mut r);
        }
        r
    }
    pub(crate) fn enhanced(self, v: &BTreeMap<String, f64>, in_moment: bool) -> bool {
        (self.rank >= 6 && v.get(CASTS).is_some_and(|n| *n >= 2.))
            || (in_moment && v.get(READY).is_some_and(|n| *n > 0.))
    }
}
