//! 银狼 LV.999 的伤害和属性修正。变身状态按当前施放者读取。
use super::{SilverWolf999, ENHANCED_BASIC};
use crate::{
    elements::Element,
    mechanics::attributes::Attribute,
    model::{ActionKind, Effect, Target},
};

pub(crate) struct BarrageHit {
    pub(crate) target: Target,
    pub(crate) ratio: f64,
    stance: f64,
}

/// 续打沿用最初的回合类型。弹数为零时仍有尾击，盲盒在对应弹数之后开启。
pub(crate) struct Barrage {
    hits: u32,
    boxes: u32,
    extra: bool,
    resume: f64,
}

impl Barrage {
    const BOX_INTERVAL: u32 = 25;

    // 0 为新施放，1 / 2 为自然 / 额外回合续打，3 / 4 为等待补位。
    pub(crate) fn queued(pending: f64) -> Option<f64> {
        if pending < 3. {
            None
        } else {
            Some(pending - 2.)
        }
    }

    pub(crate) fn start(
        resume: f64,
        extra: bool,
        remaining: impl FnOnce() -> (f64, f64),
    ) -> Result<Self, String> {
        const HITS: u32 = 100;
        const BOXES: u32 = 3;
        let (hits, boxes, extra) = if resume > 0. {
            let (hits, boxes) = remaining();
            (hits as u32, boxes as u32, resume == 2. || resume == 4.)
        } else {
            (HITS, BOXES, extra)
        };
        if hits > HITS || boxes > BOXES || boxes * Self::BOX_INTERVAL > hits {
            return Err("invalid remaining Silver Wolf barrage".into());
        }
        Ok(Self {
            hits,
            boxes,
            extra,
            resume,
        })
    }

    pub(crate) fn open_box(&mut self) -> bool {
        if self.boxes == 0 || self.hits != self.boxes * Self::BOX_INTERVAL {
            return false;
        }
        self.boxes -= 1;
        true
    }

    pub(crate) fn fire_bullet(&mut self) -> bool {
        if self.hits == 0 {
            return false;
        }
        self.hits -= 1;
        true
    }

    pub(crate) fn extend_buffs(&self) -> bool {
        self.resume == 0.
    }

    pub(crate) fn pending(&self) -> (f64, f64, f64) {
        (
            f64::from(self.hits),
            f64::from(self.boxes),
            if self.extra { 4. } else { 3. },
        )
    }

    pub(crate) fn resumed(&self) -> bool {
        self.resume > 0.
    }

    pub(crate) fn finish(self, kit: SilverWolf999) -> Vec<Effect> {
        kit.finish_basic(self.extra)
    }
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

    pub(crate) fn adds_all_weaknesses(self, ally: bool) -> bool {
        self.rank >= 6 && !ally
    }

    pub(crate) fn attribute(
        self,
        stat: Attribute,
        own: bool,
        enemy: bool,
        speed: impl FnOnce() -> f64,
        promoted: impl FnOnce() -> bool,
        transformed: impl FnOnce() -> bool,
    ) -> f64 {
        match stat {
            Attribute::CritDamage if own && promoted() => 0.4,
            Attribute::Elation if own => self.speed_elation(speed()),
            Attribute::Vulnerability if enemy => self.vulnerability(transformed()),
            Attribute::DamageBonus if enemy => -self.weaken,
            _ => 0.,
        }
    }

    pub(crate) fn moment_points(self, points: f64, enhanced: impl FnOnce() -> bool) -> f64 {
        if self.rank >= 4 && enhanced() {
            points * 6.
        } else {
            points
        }
    }

    pub(crate) fn basic_merrymaking(
        self,
        kind: Option<ActionKind>,
        transformed: impl FnOnce() -> bool,
    ) -> f64 {
        if self.rank >= 6 && kind == Some(ActionKind::Basic) && transformed() {
            0.5
        } else {
            0.
        }
    }

    /// 溢出转换用隐藏分生效前的暴击率，读取暴击率本身时直接沿用当前值。
    pub(crate) fn crit_attribute(
        self,
        stat: Attribute,
        value: f64,
        score: f64,
        raw_rate: impl FnOnce() -> Result<f64, String>,
    ) -> Result<f64, String> {
        let rate = if stat == Attribute::CritRate {
            value
        } else {
            raw_rate()?
        };
        let (crit_rate, crit_damage) = self.crit(score, rate);
        if stat == Attribute::CritRate {
            Ok(value + crit_rate)
        } else {
            Ok(value + crit_damage)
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
