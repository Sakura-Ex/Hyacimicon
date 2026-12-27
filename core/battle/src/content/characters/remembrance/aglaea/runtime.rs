//! 阿格莱雅与当前衣匠的战斗规则。重召时将衣匠绑定到新实例，织线仍指向原命中目标。
use super::weaving_keys as key;
use crate::{
    content::characters::n, content::prelude::*, elements::Element,
    mechanics::attributes::Attribute,
};

const COUNTDOWN_SPEED: f64 = 100.;
const ACTIONS: [(ActionKey, ActionKind); 4] = [
    (key::BASIC, ActionKind::Basic),
    (key::SKILL, ActionKind::Skill),
    (key::ENHANCED, ActionKind::Basic),
    (key::ULTIMATE, ActionKind::Ultimate),
];

/// 每位主人独立保存当前衣匠、织线目标、速度层数与二魂的连续行动层数。
#[derive(Clone)]
pub(crate) struct Aglaea {
    owner: UnitId,
    sprite: Option<UnitId>,
    supreme: bool,
    mark: Option<UnitId>,
    speed_stacks: u8,
    build: AglaeaBuild,
    pierce: u8,
}

/// 一次攻击组的结算结果。先结算回能与织线附伤，再检查当前衣匠能否叠层。
pub(crate) struct AttackGroupOutcome {
    pub energy: f64,
    pub extra_target: Option<UnitId>,
    stack: bool,
}

impl Aglaea {
    pub(crate) const ELEMENT: Element = Element::Thunder;

    pub(crate) fn owner_action(action: &Action) -> bool {
        ACTIONS.iter().any(|&(id, _)| action.id == id.name())
    }

    pub(crate) fn sprite_action(action: &Action) -> bool {
        action.id == key::SPRITE_SKILL.name()
    }

    /// 回放可同时包含多位阿格莱雅，强化普攻的连携对象须与主人登记的衣匠一致。
    pub(crate) fn valid_actions(owner: &[Action], sprite: &Unit) -> bool {
        let partners = owner
            .iter()
            .filter(|a| a.id == key::ENHANCED.name())
            .flat_map(|a| &a.effects)
            .filter_map(|effect| match effect {
                Effect::LinkedAttackInstance { memosprite, .. } => Some(*memosprite),
                _ => None,
            });
        owner.len() == ACTIONS.len()
            && ACTIONS
                .iter()
                .all(|&(id, kind)| owner.iter().any(|a| a.id == id.name() && a.kind == kind))
            && partners.eq([sprite.id])
            && matches!(sprite.actions.as_slice(), [a] if Self::sprite_action(a) && a.kind == ActionKind::Skill)
    }

    pub(crate) fn valid_owner(row: Option<BattleRow>, energy: f64, custom_resource: bool) -> bool {
        row == Some(BattleRow::Front) && energy == 350. && !custom_resource
    }

    pub(crate) fn valid_sprite(
        &self,
        sprite: &Memosprite,
        automatic: bool,
        inheritance: &[MemospriteInheritance],
    ) -> bool {
        let (hp_ratio, hp) = self.build.sprite_hp();
        sprite.dismiss_on_owner_death
            && automatic
            && matches!(
                sprite.position,
                BattlePosition::Line {
                    row: BattleRow::Front,
                    ..
                }
            )
            && sprite.unit.stats.max_hp == hp
            && sprite.unit.initial_hp == hp
            && sprite.unit.stats.attack == 0.
            && sprite.unit.max_energy == 0.
            && [
                (InheritedStat::MaxHp, hp_ratio),
                (InheritedStat::Attack, 1.),
            ]
            .iter()
            .all(|&(stat, ratio)| {
                inheritance.iter().any(|r| {
                    r.stat == stat && r.mode == InheritanceMode::Dynamic && r.ratio == ratio
                })
            })
    }

    pub(crate) fn new(owner: UnitId, build: AglaeaBuild) -> Self {
        Self {
            owner,
            build,
            sprite: None,
            supreme: false,
            mark: None,
            speed_stacks: 0,
            pierce: 0,
        }
    }

    pub(crate) fn owner(&self) -> UnitId {
        self.owner
    }

    pub(crate) fn sprite(&self) -> Option<UnitId> {
        self.sprite
    }

    pub(crate) fn marked(&self, target: UnitId) -> bool {
        self.mark == Some(target)
    }

    pub(crate) fn speed_stacks(&self) -> u8 {
        self.speed_stacks
    }

    pub(crate) fn member(&self, i: UnitId) -> bool {
        self.owner == i || self.sprite == Some(i)
    }

    pub(crate) fn supreme(&self) -> bool {
        self.supreme
    }

    pub(crate) fn allows(&self, actor: UnitId, action: ActionKey) -> bool {
        actor != self.owner
            || match action {
                key::ENHANCED => self.supreme(),
                key::BASIC | key::SKILL => !self.supreme(),
                _ => true,
            }
    }

    pub(crate) fn opening_energy(&self, energy: f64, maximum: f64) -> f64 {
        if self.build.point_b3 {
            (maximum * 0.5 - energy).max(0.)
        } else {
            0.
        }
    }

    pub(crate) fn technique(&self) -> Option<(f64, Effect, Target)> {
        self.build.technique.then(|| {
            (
                30.,
                Effect::AttackInstance {
                    effects: self.build.technique_effects(),
                },
                Target::EnemyRandomUniform,
            )
        })
    }

    pub(crate) fn mark_after_technique(&mut self, target: Option<UnitId>) {
        self.mark = target;
    }

    pub(crate) fn before_action(&mut self, actor: Option<UnitId>) {
        if self.build.eidolons >= 2 {
            self.pierce = if actor.is_some_and(|i| self.member(i)) {
                (self.pierce + 1).min(3)
            } else {
                0
            };
        }
    }

    pub(crate) fn preferred_target(&self, actor: UnitId, action: ActionKey) -> Option<UnitId> {
        if self.member(actor) && matches!(action, key::BASIC | key::ENHANCED | key::SPRITE_SKILL) {
            self.mark
        } else {
            None
        }
    }

    /// 兼容未登记治疗评分的旧场景。新装配使用 Skill21 的单体回复曲线。
    pub(crate) fn auto(
        &self,
        actor: UnitId,
        action: ActionKey,
        hp: impl FnOnce(UnitId) -> (f64, f64),
    ) -> bool {
        self.owner != actor
            || action != key::SKILL
            || self.sprite.is_none_or(|i| {
                let (current, maximum) = hp(i);
                current < maximum * 0.5
            })
    }

    pub(crate) fn enter(&mut self, sprite: UnitId) {
        self.sprite = Some(sprite);
    }

    /// 解除当前实例与姿态，按行迹保留速度层数，返回离场回能。
    pub(crate) fn exit(&mut self) -> f64 {
        self.supreme = false;
        self.sprite = None;
        self.speed_stacks = if self.build.point_b2 {
            self.speed_stacks.min(1)
        } else {
            0
        };
        20.
    }

    pub(crate) fn immune(&self, actor: UnitId, kind: StatusKind) -> bool {
        kind == StatusKind::Control && self.sprite == Some(actor) && self.supreme()
    }

    pub(crate) fn heal_ratio(&self, actor: UnitId, action: ActionKey) -> Option<f64> {
        if actor != self.owner {
            return None;
        }
        match action {
            key::SKILL => Some(self.build.skill_heal_ratio()),
            key::ULTIMATE => Some(1.),
            _ => None,
        }
    }

    pub(crate) fn heal(ratio: f64, max_hp: f64) -> Effect {
        Effect::DynamicHeal {
            amount: n(ratio * max_hp),
            target: Target::AbilityTarget,
        }
    }

    /// 终结技每次重新计满一条，战技沿用已有的到期时点。
    pub(crate) fn after_cast(&mut self, action: ActionKey, summoned: bool) -> (bool, Option<f64>) {
        let ultimate = action == key::ULTIMATE;
        let reset = ultimate && self.sprite.is_some();
        self.supreme |= reset;
        (ultimate || summoned, reset.then_some(COUNTDOWN_SPEED))
    }

    // 攻击力、穿透和无视防御由衣匠动态继承，给主人加一次即可。
    pub(crate) fn attribute(
        &self,
        actor: UnitId,
        stat: Attribute,
        owner_alive: bool,
        base_speed: impl FnOnce() -> f64,
        speed: impl Fn(UnitId) -> f64,
    ) -> f64 {
        match stat {
            Attribute::Vulnerability
                if self.mark == Some(actor) && self.build.eidolons >= 1 && owner_alive =>
            {
                0.15
            }
            Attribute::Speed if self.sprite == Some(actor) => {
                self.build.sprite_speed_per_stack() * f64::from(self.speed_stacks)
            }
            _ if actor != self.owner => 0.,
            Attribute::DefenseIgnore => 0.14 * f64::from(self.pierce),
            _ if !self.supreme() => 0.,
            Attribute::Speed => {
                base_speed() * self.build.owner_speed_per_stack() * f64::from(self.speed_stacks)
            }
            Attribute::ResistancePenetration if self.build.eidolons >= 6 => 0.2,
            Attribute::Attack if self.build.point_b1 => self
                .sprite
                .map_or(0., |i| 7.2 * speed(self.owner) + 3.6 * speed(i)),
            _ => 0.,
        }
    }

    pub(crate) fn mark_on_attack(
        &mut self,
        actor: UnitId,
        action: ActionKey,
        target: Option<UnitId>,
    ) {
        if self.owner == actor
            && self.sprite.is_some()
            && matches!(action, key::BASIC | key::ENHANCED)
        {
            self.mark = target;
        }
    }

    pub(crate) fn after_attack_group(
        &self,
        actor: UnitId,
        action: ActionKey,
        targets: &[UnitId],
    ) -> Option<AttackGroupOutcome> {
        if self.sprite.is_none()
            || !self.member(actor)
            || !matches!(action, key::BASIC | key::ENHANCED | key::SPRITE_SKILL)
        {
            return None;
        }
        let marked = self.mark.filter(|i| targets.contains(i));
        let own = actor == self.owner;
        Some(AttackGroupOutcome {
            energy: if marked.is_some() && self.build.eidolons >= 1 {
                20.
            } else {
                0.
            },
            extra_target: marked.filter(|_| own),
            stack: if own {
                self.build.eidolons >= 4 && !targets.is_empty()
            } else {
                marked.is_some()
            },
        })
    }

    pub(crate) fn thread(&self) -> Effect {
        self.build.thread()
    }

    fn stack_cap(&self) -> u8 {
        if self.build.eidolons >= 4 {
            7
        } else {
            6
        }
    }

    pub(crate) fn maximize_stacks(&mut self) {
        self.speed_stacks = self.stack_cap();
    }

    /// 织线结算可能改变在场实例，叠层时再取当前衣匠。
    pub(crate) fn stack_after_group(&mut self, group: &AttackGroupOutcome) -> Option<UnitId> {
        let sprite = self.sprite.filter(|_| group.stack)?;
        let cap = self.stack_cap();
        self.speed_stacks = (self.speed_stacks + 1).min(cap);
        Some(sprite)
    }

    pub(crate) fn pair_bonus(
        &self,
        actor: UnitId,
        action: ActionKey,
        speed: impl FnOnce() -> f64,
        extra: impl FnOnce() -> f64,
    ) -> Option<f64> {
        if action != key::ENHANCED || !self.member(actor) || !self.supreme() {
            return None;
        }
        let speed = speed();
        let speed_bonus = if self.build.eidolons < 6 {
            0.
        } else if speed > 320. {
            0.6
        } else if speed > 240. {
            0.3
        } else if speed > 160. {
            0.1
        } else {
            0.
        };
        Some(speed_bonus + extra())
    }

    pub(crate) fn sprite_energy(&self, actor: UnitId, action: ActionKey) -> Option<f64> {
        (self.sprite == Some(actor) && action == key::SPRITE_SKILL).then_some(10.)
    }
}
