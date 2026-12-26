use super::*;
use crate::variables::ValueKey;
use std::sync::LazyLock;

static SCORE_KEY: LazyLock<ValueKey> = LazyLock::new(|| SCORE.into());
static REMAIN_KEY: LazyLock<ValueKey> = LazyLock::new(|| REMAIN.into());
static CHANCE_KEY: LazyLock<ValueKey> = LazyLock::new(|| CHANCE.into());
static ARMED_KEY: LazyLock<ValueKey> = LazyLock::new(|| ARMED.into());

/// 组装时准备只读效果和键。各场战斗的资源值由持有者保存，写入时结算跨档奖励和变身续时。
pub(super) fn prepare_effects() {
    for key in [&SCORE_KEY, &REMAIN_KEY, &CHANCE_KEY, &ARMED_KEY] {
        LazyLock::force(key);
    }
    for effect in [&CONTROL, &CAST_20, &CAST_40] {
        LazyLock::force(effect);
    }
    LazyLock::force(&SP_REQUESTS);
    LazyLock::force(&FINISH);
    LazyLock::force(&RETAIN);
}

static CONTROL: LazyLock<Effect> = LazyLock::new(|| {
    at_least(
        &ARMED_KEY,
        1.,
        vec![
            set(&ARMED_KEY, n(0.)),
            Effect::AddModifier {
                id: FIREWALL.into(),
                stacks: n(1.),
                target: Target::AllAllies,
            },
        ],
    )
});
static CAST_20: LazyLock<Effect> = LazyLock::new(|| gain(20.));
static CAST_40: LazyLock<Effect> = LazyLock::new(|| gain(40.));
static FINISH: LazyLock<[Effect; 2]> = LazyLock::new(|| Transformation::finish_effects(0.));
static RETAIN: LazyLock<[Effect; 2]> = LazyLock::new(|| Transformation::finish_effects(0.2));
static SP_REQUESTS: LazyLock<[Effect; 3]> =
    LazyLock::new(|| [1, 2, 3].map(Transformation::sp_request));

fn var(key: &ValueKey) -> Expr {
    Expr::Variable { key: key.clone() }
}
fn set(key: &ValueKey, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.clone(),
        value,
        target: Target::SelfUnit,
    }
}

fn add(key: &ValueKey, amount: f64) -> Effect {
    set(
        key,
        Expr::Add {
            left: Box::new(var(key)),
            right: Box::new(n(amount)),
        },
    )
}
fn scale(key: &ValueKey, ratio: f64) -> Effect {
    set(
        key,
        Expr::Multiply {
            left: Box::new(var(key)),
            right: Box::new(n(ratio)),
        },
    )
}
pub(super) fn gain(amount: f64) -> Effect {
    add(&SCORE_KEY, amount)
}
pub(super) fn reset() -> Effect {
    set(&CHANCE_KEY, n(1.))
}
fn extra() -> Vec<Effect> {
    vec![
        add(&REMAIN_KEY, 1.),
        // 二魂达分奖励使用普通回合档。跨波续射另走中断动作的连携入口。
        Effect::RequestExtraTurn {
            priority: InsertActionPriority::Normal,
        },
    ]
}
fn at_least(key: &ValueKey, value: f64, effects: Vec<Effect>) -> Effect {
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
pub(super) const ARMED: &str = "silver_wolf_999/firewall_ready";
pub(super) fn arm_firewall() -> Effect {
    set(&ARMED_KEY, n(1.))
}
impl SilverWolf999 {
    pub(crate) fn score_rewards(&self) -> bool {
        self.rank >= 2
    }

    pub(super) fn firewall(self, source_ally: bool, target_ally: bool) -> Option<&'static Effect> {
        (!source_ally && target_ally).then_some(&*CONTROL)
    }
    pub(crate) fn elation_rules(self, borrow: f64) -> ElationSkillRules {
        ElationSkillRules {
            extra_banger_turns: 0,
            borrow,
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
    pub(crate) fn on_punchlines(self, amount: f64, score: impl FnOnce() -> f64) -> Option<f64> {
        (amount > 0.).then(|| score() + amount)
    }

    /// 即使施放强化欢愉技，获得「好活当赏」的奖励仍归于原欢愉技。
    pub(crate) fn banger_reward(self, amount: f64, promoted: bool) -> Option<f64> {
        promoted.then_some(amount * 0.2)
    }

    pub(crate) fn on_cast(
        self,
        kind: ActionKind,
        points: impl FnOnce() -> f64,
    ) -> Option<&'static Effect> {
        if kind != ActionKind::Elation || !self.b2 {
            return None;
        }
        let points = points();
        if points >= 40. {
            Some(&CAST_40)
        } else if points >= 20. {
            Some(&CAST_20)
        } else {
            None
        }
    }
    pub(super) fn box_kind(self, roll: f64, source: BoxSource, sp: f64, score: f64) -> BoxReward {
        if source == BoxSource::Technique {
            return BoxReward::Punchlines;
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
            BoxReward::TrueDamage
        } else if draw < 1. + egg {
            BoxReward::SkillPoints
        } else {
            BoxReward::Punchlines
        }
    }
    pub(super) fn box_effects(self, kind: BoxReward) -> &'static [Effect] {
        static SP: [Effect; 1] = [Effect::SkillPoints {
            amount: Expr::Constant { value: 2. },
        }];
        static POINTS: [Effect; 1] = [Effect::GainPunchlines { amount: 3. }];
        match kind {
            BoxReward::SkillPoints => &SP,
            BoxReward::Punchlines => &POINTS,
            BoxReward::TrueDamage => &[],
        }
    }
}

/// 变身的行为定义。剩余回合始终由持有者的 `REMAIN` 保存，场景初值和战斗写入共用该值。
pub(super) struct Transformation;

impl Transformation {
    /// 每跨过一档隐藏分就延长一回合，并按原顺序请求额外回合。
    pub(super) fn on_score(old: f64, new: f64) -> Vec<Effect> {
        ((old / 120.).floor() as u32..(new / 120.).floor() as u32)
            .flat_map(|_| extra())
            .collect()
    }
    /// 先写入三回合，再结算已有隐藏分和行迹奖励。追加回合沿用同一个剩余回合变量。
    pub(super) fn enter(kit: SilverWolf999) -> Vec<Effect> {
        let mut effects = vec![set(&REMAIN_KEY, n(3.)), reset()];
        if kit.score_rewards() {
            for threshold in [120., 240., 360.] {
                effects.push(at_least(&SCORE_KEY, threshold, extra()));
            }
        }
        if kit.b3 {
            effects.push(gain(20.));
        }
        effects.push(Effect::Advance {
            fraction: 1.,
            target: Target::SelfUnit,
        });
        effects
    }
    /// 完整弹幕结束后扣次，最后一次按星魂保留隐藏分。玩法额外回合不扣次。
    pub(super) fn finish_basic(kit: SilverWolf999, extra: bool) -> &'static [Effect] {
        if kit.preserve_extra_turns && extra {
            &[]
        } else if kit.rank >= 1 {
            &*RETAIN
        } else {
            &*FINISH
        }
    }
    fn finish_effects(retained: f64) -> [Effect; 2] {
        [
            add(&REMAIN_KEY, -1.),
            Effect::Conditional {
                condition: Condition::Compare {
                    left: var(&REMAIN_KEY),
                    comparison: Comparison::LessEqual,
                    right: n(0.),
                },
                then_effects: vec![scale(&SCORE_KEY, retained)],
                else_effects: vec![],
            },
        ]
    }
    /// 变身期间按队友实际消耗的战技点逐次判定盲盒。
    pub(super) fn on_sp(
        ctx: &mut dyn crate::model::performers::UnitContext,
        sp: u8,
    ) -> Result<(), String> {
        if ctx.own() || sp == 0 {
            return Ok(());
        }
        if let Some(effect) = SP_REQUESTS.get(usize::from(sp - 1)) {
            ctx.effects(std::slice::from_ref(effect))
        } else {
            ctx.effects(&[Self::sp_request(sp)])
        }
    }
    fn sp_request(sp: u8) -> Effect {
        Effect::Conditional {
            condition: Condition::HasBanger,
            then_effects: vec![Effect::Repeat {
                count: n(f64::from(sp)),
                effects: vec![Effect::DynamicChance {
                    probability: var(&CHANCE_KEY),
                    effects: vec![
                        scale(&CHANCE_KEY, 0.2),
                        Effect::Request {
                            kind: RequestKind::FollowUp,
                            action: Some(BOX.into()),
                            target: Target::SelfUnit,
                        },
                    ],
                }],
            }],
            else_effects: vec![],
        }
    }
}
