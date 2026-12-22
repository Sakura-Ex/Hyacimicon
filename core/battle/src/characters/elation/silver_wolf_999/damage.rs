//! 银狼 LV.999 的伤害和属性修正。变身状态按当前施放者读取。
use super::{SilverWolf999, ENHANCED_BASIC};
use crate::{
    elements::Element,
    mechanics::attributes::Attribute,
    model::{Effect, Target},
};

pub(crate) struct BarrageHit {
    pub(crate) target: Target,
    pub(crate) ratio: f64,
    stance: f64,
}

impl BarrageHit {
    /// 没有好活当赏时，弹幕改用实时攻击力。欢愉伤害跳过攻击力读取。
    pub(crate) fn direct_base(
        &self,
        banger: f64,
        attack: impl FnOnce() -> Result<f64, String>,
    ) -> Result<Option<f64>, String> {
        if banger > 0. {
            return Ok(None);
        }
        Ok(Some(attack()? * self.ratio))
    }

    pub(crate) fn toughness(&self, kit: SilverWolf999) -> Option<Effect> {
        Some(Effect::ElementalToughness {
            amount: self.stance,
            element: SilverWolf999::BARRAGE_ELEMENT,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage: kit.break_damage?,
            target: self.target,
        })
    }
}

impl SilverWolf999 {
    pub(crate) const BARRAGE_ELEMENT: Element = Element::Imaginary;
    pub(crate) const BARRAGE: (u32, u32) = (100, 3);
    const BOX_INTERVAL: u32 = 25;

    pub(crate) fn valid_barrage(hits: u32, boxes: u32) -> bool {
        hits <= Self::BARRAGE.0 && boxes <= Self::BARRAGE.1 && boxes * Self::BOX_INTERVAL <= hits
    }

    pub(crate) fn opens_box(hits: u32, boxes: u32) -> bool {
        boxes > 0 && hits == boxes * Self::BOX_INTERVAL
    }

    /// 普通弹命中当前落点，收尾一击按当时的敌人数平分。
    pub(crate) fn bullet(self, count: usize, score: f64) -> BarrageHit {
        let (target, ratio, stance) = if count == 0 {
            (Target::ContextTarget, self.hit_ratio, 0.1)
        } else {
            (Target::AllEnemies, self.final_ratio / count as f64, 10.)
        };
        BarrageHit {
            target,
            ratio: ratio * (1. + self.enhancement(score)),
            stance,
        }
    }

    /// 秘技把当前笑点乘区换成固定 99 点。强化普攻插入的盲盒才读隐藏分。
    pub(crate) fn box_hit(
        self,
        count: usize,
        technique: bool,
        action: &str,
        multiplier: impl Fn(f64) -> f64,
        points: impl FnOnce() -> f64,
        score: impl FnOnce() -> f64,
    ) -> BarrageHit {
        let mut ratio = self.box_ratio / count as f64;
        if technique {
            ratio *= multiplier(99.) / multiplier(points());
        } else if action == ENHANCED_BASIC {
            ratio *= 1. + self.enhancement(score());
        }
        BarrageHit {
            target: Target::AllEnemies,
            ratio,
            stance: 10.,
        }
    }

    pub(crate) fn box_roll(
        technique: bool,
        draw: impl FnOnce(u32, u32) -> Result<u32, String>,
    ) -> Result<f64, String> {
        const SCALE: u32 = 1_000_000;
        if technique {
            return Ok(0.);
        }
        Ok(f64::from(draw(0, SCALE - 1)?) / f64::from(SCALE))
    }

    pub(crate) fn box_true_damage(kind: u8, total: f64) -> Option<f64> {
        (kind == 1 && total > 0.).then_some(total * 0.2)
    }

    pub(crate) fn box_target(
        targets: impl Iterator<Item = usize>,
        hp: impl Fn(usize) -> f64,
    ) -> Option<usize> {
        targets.max_by(|&a, &b| hp(a).total_cmp(&hp(b)).then(b.cmp(&a)))
    }

    pub(crate) fn adds_all_weaknesses(self) -> bool {
        self.rank >= 6
    }

    pub(crate) fn promotion_crit_damage(promoted: bool) -> f64 {
        if promoted {
            0.4
        } else {
            0.
        }
    }

    pub(crate) fn enemy_damage_bonus(self) -> f64 {
        -self.weaken
    }

    pub(crate) fn moment_points(self, points: f64, enhanced: impl FnOnce() -> bool) -> f64 {
        if self.rank >= 4 && enhanced() {
            points * 6.
        } else {
            points
        }
    }

    pub(crate) fn basic_merrymaking(self, enhanced: impl FnOnce() -> bool) -> f64 {
        if self.rank >= 6 && enhanced() {
            0.5
        } else {
            0.
        }
    }

    pub(crate) fn crit_bonus(self, stat: Attribute, score: f64, rate: f64) -> f64 {
        let (crit_rate, crit_damage) = self.crit(score, rate);
        if stat == Attribute::CritRate {
            crit_rate
        } else {
            crit_damage
        }
    }

    pub(crate) fn weakness_resistance(base: f64) -> f64 {
        if base > 0. {
            0.
        } else if base == 0. {
            -0.2
        } else {
            base
        }
    }
}
