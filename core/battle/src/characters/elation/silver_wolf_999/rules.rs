use super::*;
use crate::characters::{set, var};

fn add(key: &str, amount: f64) -> Effect {
    set(
        key,
        Expr::Add {
            left: Box::new(var(key)),
            right: Box::new(n(amount)),
        },
    )
}
fn scale(key: &str, ratio: f64) -> Effect {
    set(
        key,
        Expr::Multiply {
            left: Box::new(var(key)),
            right: Box::new(n(ratio)),
        },
    )
}
pub(super) fn gain(amount: f64) -> Effect {
    add(SCORE, amount)
}
pub(super) fn reset() -> Effect {
    set(CHANCE, n(1.))
}
fn extra() -> Vec<Effect> {
    vec![
        add(REMAIN, 1.),
        Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::SelfUnit,
        },
    ]
}
fn at_least(key: &str, value: f64, effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::Compare {
            left: var(key),
            comparison: Comparison::GreaterEqual,
            right: n(value),
        },
        then_effects: effects,
        else_effects: vec![],
    }
}
const ARMED: &str = "silver_wolf_999/firewall_ready";
pub(super) fn arm_firewall() -> Effect {
    set(ARMED, n(1.))
}
impl SilverWolf999 {
    pub(crate) fn allows(
        id: &str,
        remaining: Option<f64>,
        score: impl FnOnce() -> Option<f64>,
    ) -> bool {
        match id {
            ULT => !Self::transformed(remaining) && score().is_some_and(|n| n >= ULT_THRESHOLD),
            BASIC | SKILL => !Self::transformed(remaining),
            ENHANCED_BASIC => Self::transformed(remaining),
            _ => true,
        }
    }

    pub(crate) fn limit_score(value: f64, promoted: bool) -> f64 {
        value.clamp(0., if promoted { 360. } else { 300. })
    }

    pub(crate) fn score_rewards(&self) -> bool {
        self.rank >= 2
    }

    pub(crate) fn firewall(self, source_ally: bool, target_ally: bool) -> Option<Effect> {
        if source_ally || !target_ally {
            return None;
        }
        Some(at_least(
            ARMED,
            1.,
            vec![
                set(ARMED, n(0.)),
                Effect::AddModifier {
                    id: FIREWALL.into(),
                    stacks: n(1.),
                    target: Target::AllAllies,
                },
            ],
        ))
    }
    pub(crate) fn variables(self) -> Vec<(&'static str, f64)> {
        vec![
            (SCORE, 0.),
            (ARMED, 1.),
            (REMAIN, 0.),
            (CHANCE, 1.),
            (HITS, 0.),
            (BOXES, 0.),
            (RESUME, 0.),
        ]
    }
    pub(crate) fn elation_rules(self) -> ElationSkillRules {
        ElationSkillRules {
            extra_banger_turns: 0,
            borrow: if self.war { 1. } else { 0. },
            fixed_punchlines: 20.,
            merrymaking: self.merrymaking,
            aha_speed_bonus: 0.,
        }
    }
    pub(crate) fn crit(self, score: f64, rate: f64) -> (f64, f64) {
        let per = self.talent * 0.01;
        let bonus = (score * per).min((1. - rate).max(0.));
        (bonus, 2. * (score * per - bonus))
    }
    pub(crate) fn basic_borrow(self) -> f64 {
        self.borrow
    }
    pub(crate) fn speed_elation(self, speed: f64) -> f64 {
        self.elation
            + if self.b1 && speed >= 160. {
                0.5 + (speed - 160.).floor().min(100.) * 0.02
            } else {
                0.
            }
    }
    pub(crate) fn amplification(self, score: f64) -> f64 {
        ((score / 60.).floor().min(self.max_tier) - 2.).max(0.) * self.tier
    }
    pub(crate) fn enhancement(self, score: f64) -> f64 {
        (score / 60.).floor().min(self.max_tier) * 0.15
    }
    pub(crate) fn vulnerability(self, transformed: bool) -> f64 {
        self.vulnerable
            + if transformed && self.rank >= 1 {
                0.2
            } else {
                0.
            }
    }
    pub(crate) fn on_punchlines(self, amount: f64, score: impl FnOnce() -> f64) -> Option<f64> {
        (amount > 0.).then(|| score() + amount)
    }

    /// 即使施放强化欢愉技，获得「好活当赏」的奖励仍归于原欢愉技。
    pub(crate) fn banger_action(
        self,
        amount: f64,
        promoted: bool,
    ) -> Option<(&'static str, Effect)> {
        promoted.then(|| (ELATION, gain(amount * 0.2)))
    }

    pub(crate) fn on_cast(self, kind: ActionKind, points: impl FnOnce() -> f64) -> Option<Effect> {
        if kind != ActionKind::Elation || !self.b2 {
            return None;
        }
        let points = points();
        if points >= 40. {
            Some(gain(40.))
        } else if points >= 20. {
            Some(gain(20.))
        } else {
            None
        }
    }
    pub(crate) fn transformed(remaining: Option<f64>) -> bool {
        remaining.is_some_and(|n| n > 0.)
    }
    pub(crate) fn immune(kind: StatusKind, transformed: impl FnOnce() -> bool) -> bool {
        kind == StatusKind::Control && transformed()
    }
    pub(crate) fn on_score(remaining: Option<f64>, old: f64, new: f64) -> Vec<Effect> {
        if !Self::transformed(remaining) {
            return vec![];
        }
        ((old / 120.).floor() as u32..(new / 120.).floor() as u32)
            .flat_map(|_| extra())
            .collect()
    }
    pub(super) fn enter(self) -> Vec<Effect> {
        let mut effects = vec![set(REMAIN, n(3.)), reset()];
        if self.score_rewards() {
            for threshold in [120., 240., 360.] {
                effects.push(at_least(SCORE, threshold, extra()));
            }
        }
        if self.b3 {
            effects.push(gain(20.));
        }
        effects.push(Effect::Advance {
            fraction: 1.,
            target: Target::SelfUnit,
        });
        effects
    }
    pub(crate) fn finish_basic(self, extra: bool) -> Vec<Effect> {
        if self.war && extra {
            return vec![];
        }
        vec![
            add(REMAIN, -1.),
            Effect::Conditional {
                condition: Condition::Compare {
                    left: var(REMAIN),
                    comparison: Comparison::LessEqual,
                    right: n(0.),
                },
                then_effects: vec![scale(SCORE, if self.rank >= 1 { 0.2 } else { 0. })],
                else_effects: vec![],
            },
        ]
    }
    pub(crate) fn on_sp(self, sp: u8, own: bool, transformed: bool) -> Vec<Effect> {
        if own || !transformed || sp == 0 {
            return vec![];
        }
        vec![Effect::Conditional {
            condition: Condition::HasBanger,
            then_effects: vec![Effect::Repeat {
                count: n(f64::from(sp)),
                effects: vec![Effect::DynamicChance {
                    probability: var(CHANCE),
                    effects: vec![
                        scale(CHANCE, 0.2),
                        Effect::Request {
                            kind: RequestKind::FollowUp,
                            action: Some(BOX.into()),
                            target: Target::SelfUnit,
                        },
                    ],
                }],
            }],
            else_effects: vec![],
        }]
    }
    pub(crate) fn box_kind(self, roll: f64, technique: bool, sp: f64, score: f64) -> u8 {
        if technique {
            return 3;
        }
        let egg = if sp <= 1. {
            10.
        } else if sp >= 5. {
            0.001
        } else if sp >= 4. {
            0.1
        } else {
            1.
        };
        let bean = if score < 60. {
            10.
        } else if score >= 300. {
            0.001
        } else if score >= 120. {
            0.1
        } else {
            1.
        };
        let draw = roll * (1. + egg + bean);
        if draw < 1. {
            1
        } else if draw < 1. + egg {
            2
        } else {
            3
        }
    }
    pub(crate) fn box_effects(self, kind: u8) -> Vec<Effect> {
        match kind {
            2 => vec![Effect::SkillPoints { amount: n(2.) }],
            3 => vec![Effect::GainPunchlines { amount: 3. }],
            _ => vec![],
        }
    }
}
