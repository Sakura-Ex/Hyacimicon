//! 凿破大荒。每段在首击前判定击破状态，尾击与连击共用同一攻击和主目标。
use super::*;
const BLADE: ActionKey = ActionKey::new("feixiao/blade");
const AXE: ActionKey = ActionKey::new("feixiao/axe");
/// 连击调度按键查询剩余段数，飞霄的每段攻击直接扣减同一槽。
pub(crate) const LEFT: VariableKey = VariableKey::new(3, "feixiao/remaining");
pub(super) const STACKS: VariableKey = VariableKey::new(4, "feixiao/ultimate_stacks");

fn broken() -> Condition {
    Condition::ToughnessBroken {
        target: AbilityTarget,
    }
}

/// 一魂在每段结束后叠层，最多五层，尾击仍读取本次终结技的层数。
pub(crate) fn scaled(ratio: E) -> E {
    times(ratio, add(n(1.), times(n(0.1), STACKS.read())))
}

/// 每次命中都按当前目标状态结算削韧，终结技无视属性弱点。
fn hit(b: &CharacterBuild, ratio: E, part: f64, stance: f64) -> Vec<Effect> {
    let mut hits = vec![crate::content::characters::attack_damage(
        Wind,
        AbilityTarget,
        AttackType::Ultimate,
        times(scaled(ratio), n(part)),
    )];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        let drain = |efficiency| Effect::ElementalToughness {
            amount: stance * part,
            element: Wind,
            ignore_weakness: 1.,
            efficiency,
            super_break: None,
            break_damage,
            target: AbilityTarget,
        };
        hits.push(branch(broken(), vec![drain(0.)], vec![drain(1.)]));
    }
    hits
}

/// 二行迹让终结技命中同时参与追击类增益与队友计数。
fn classify(b: &CharacterBuild, effects: Vec<Effect>) -> Vec<Effect> {
    if b.traces.b2 {
        vec![Effect::WithAttackTypeAlias {
            original: AttackType::Ultimate,
            regarded_as: AttackType::Insert,
            effects,
        }]
    } else {
        effects
    }
}

/// 闪裂刃舞分两次命中，钺贯天冲一次命中。选招与击破状态相符时追加倍率。
/// 匹配击破状态的倍率、未匹配倍率、尾击及各段附加效果均在动作执行时求值。
pub(crate) struct Ultimate {
    pub matched: E,
    pub unmatched: E,
    pub finisher: E,
    /// 每次施放开始时写入本次段数，连击期间战勋变化留到下次施放生效。
    pub segments: Effect,
    pub after_choice: Vec<Effect>,
    pub after_finisher: Vec<Effect>,
    pub cleanup: Vec<Effect>,
}

impl Ultimate {
    pub(super) fn new(b: &CharacterBuild) -> Self {
        let steps = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
        let ratio = 0.36 + 0.024 * steps;
        Self {
            matched: n(ratio + (0.15 + 0.015 * steps)),
            unmatched: n(ratio),
            finisher: n(0.96 + 0.064 * steps),
            segments: LEFT.set(n(6.)),
            after_choice: vec![],
            after_finisher: vec![],
            cleanup: vec![LEFT.set(n(0.)), STACKS.set(n(0.))],
        }
    }
    fn choice(&self, b: &CharacterBuild, blade: bool) -> Action {
        let damage = |matched: bool| {
            let value = if matched {
                self.matched.clone()
            } else {
                self.unmatched.clone()
            };
            if blade {
                let mut hits = hit(b, value.clone(), 0.1, 5.);
                hits.extend(hit(b, value, 0.9, 5.));
                hits
            } else {
                hit(b, value, 1., 5.)
            }
        };
        let mut effects = vec![branch(broken(), damage(blade), damage(!blade))];
        effects.extend(self.after_choice.clone());
        if b.eidolons >= 1 {
            effects.push(STACKS.set(E::Minimum {
                left: add(STACKS.read(), n(1.)).into(),
                right: n(5.).into(),
            }));
        }
        effects.push(LEFT.set(add(LEFT.read(), n(-1.))));
        action(
            if blade { BLADE } else { AXE },
            ActionKind::FollowUp,
            classify(b, effects),
        )
    }

    /// 本次段数由施放前的勋阶决定。主目标提前退场时也要清理本次计数。
    /// 登记两种连击选择、主目标锁定和终结技结束时的清理效果。
    pub(super) fn install(self, scene: &mut CharacterSetup<'_>, b: &CharacterBuild) {
        let blade = self.choice(b, true);
        let axe = self.choice(b, false);
        let mut finish = hit(b, self.finisher, 1., 0.);
        finish.extend(self.after_finisher);
        scene.add_action(action(
            ULT,
            ActionKind::Ultimate,
            vec![self.segments, STACKS.set(n(0.))],
        ));
        scene.add_action(blade);
        scene.add_action(axe);
        scene.set_combo_sequence(ComboSequence {
            ultimate: ULT.into(),
            broken: BLADE.into(),
            intact: AXE.into(),
            remaining: LEFT.id(),
            finish: classify(b, finish),
        });
        scene.add_trigger(own_hook(
            scene.owner(),
            BattleEvent::ActionEnd,
            Some(ULT),
            self.cleanup,
        ));
    }
}
