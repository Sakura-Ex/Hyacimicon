//! 阿格莱雅与当前衣匠的战斗规则。单位索引只在本场有效，重新召唤时绑定新实例。
use crate::{characters::n, elements::Element, mechanics::attributes::Attribute, model::*};

const COUNTDOWN_SPEED: f64 = 100.;
const ACTIONS: [(&str, ActionKind); 4] = [
    (AGLAEA_BASIC, ActionKind::Basic),
    (AGLAEA_SKILL, ActionKind::Skill),
    (AGLAEA_ENHANCED_BASIC, ActionKind::Basic),
    (AGLAEA_ULTIMATE, ActionKind::Ultimate),
];

pub(crate) struct Aglaea {
    owner: usize,
    sprite: Option<usize>,
    deadline: Option<f64>,
    mark: Option<usize>,
    speed_stacks: u8,
    build: AglaeaBuild,
    pierce: u8,
}

pub(crate) struct AttackGroupOutcome {
    pub energy: f64,
    pub thread: Option<usize>,
    stack: bool,
}

impl Aglaea {
    pub(crate) const ELEMENT: Element = Element::Thunder;
    pub(crate) const TRACE: &str = "aglaea.trace";
    pub(crate) const TECHNIQUE: &str = "aglaea.technique";
    pub(crate) const EXIT: &str = "garmentmaker.exit";
    pub(crate) const WEAVE: &str = "cyrene.weave";

    pub(crate) fn sprite_id(owner: &str) -> String {
        format!("{owner}/garmentmaker")
    }

    pub(crate) fn owner_action(action: &Action) -> bool {
        ACTIONS.iter().any(|&(id, _)| action.id == id)
    }

    pub(crate) fn sprite_action(action: &Action) -> bool {
        action.id == GARMENTMAKER_SKILL
    }

    pub(crate) fn valid_actions(owner: &[Action], sprite: &[Action]) -> bool {
        owner.len() == ACTIONS.len()
            && ACTIONS
                .iter()
                .all(|&(id, kind)| owner.iter().any(|a| a.id == id && a.kind == kind))
            && matches!(sprite, [a] if Self::sprite_action(a) && a.kind == ActionKind::Skill)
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

    pub(crate) fn new(owner: usize, build: AglaeaBuild) -> Self {
        Self {
            owner,
            build,
            sprite: None,
            deadline: None,
            mark: None,
            speed_stacks: 0,
            pierce: 0,
        }
    }

    pub(crate) fn owner(&self) -> usize {
        self.owner
    }

    pub(crate) fn sprite(&self) -> Option<usize> {
        self.sprite
    }

    pub(crate) fn marked(&self, target: usize) -> bool {
        self.mark == Some(target)
    }

    pub(crate) fn speed_stacks(&self) -> u8 {
        self.speed_stacks
    }

    pub(crate) fn member(&self, i: usize) -> bool {
        self.owner == i || self.sprite == Some(i)
    }

    pub(crate) fn supreme(&self) -> bool {
        self.deadline.is_some()
    }

    pub(crate) fn allows(&self, actor: usize, action: &str) -> bool {
        actor != self.owner
            || match action {
                AGLAEA_ENHANCED_BASIC => self.supreme(),
                AGLAEA_BASIC | AGLAEA_SKILL => !self.supreme(),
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

    pub(crate) fn mark_after_technique(&mut self, target: Option<usize>) {
        self.mark = target;
    }

    pub(crate) fn before_action(&mut self, actor: Option<usize>) {
        if self.build.eidolons >= 2 {
            self.pierce = if actor.is_some_and(|i| self.member(i)) {
                (self.pierce + 1).min(3)
            } else {
                0
            };
        }
    }

    pub(crate) fn preferred_target(&self, actor: usize, action: &str) -> Option<usize> {
        if self.member(actor)
            && matches!(
                action,
                AGLAEA_BASIC | AGLAEA_ENHANCED_BASIC | GARMENTMAKER_SKILL
            )
        {
            self.mark
        } else {
            None
        }
    }

    pub(crate) fn auto(
        &self,
        actor: usize,
        action: &str,
        hp: impl FnOnce(usize) -> (f64, f64),
    ) -> bool {
        self.owner != actor
            || action != AGLAEA_SKILL
            || self.sprite.is_none_or(|i| {
                let (current, maximum) = hp(i);
                current < maximum * 0.5
            })
    }

    pub(crate) fn enter(&mut self, sprite: usize, owner_speed: f64) -> f64 {
        self.sprite = Some(sprite);
        owner_speed * 0.35
    }

    pub(crate) fn exit(&mut self) -> f64 {
        self.deadline = None;
        self.sprite = None;
        self.speed_stacks = if self.build.point_b2 {
            self.speed_stacks.min(1)
        } else {
            0
        };
        20.
    }

    pub(crate) fn immune(&self, actor: usize, kind: StatusKind) -> bool {
        kind == StatusKind::Control && self.sprite == Some(actor) && self.supreme()
    }

    pub(crate) fn heal_ratio(&self, actor: usize, action: &str) -> Option<f64> {
        if actor != self.owner {
            return None;
        }
        match action {
            AGLAEA_SKILL => Some(self.build.skill_heal_ratio()),
            AGLAEA_ULTIMATE => Some(1.),
            _ => None,
        }
    }

    pub(crate) fn heal(ratio: f64, max_hp: f64) -> Effect {
        Effect::DynamicHeal {
            amount: n(ratio * max_hp),
            target: Target::AbilityTarget,
        }
    }

    pub(crate) fn resume_countdown(&mut self, elapsed: f64) {
        if let Some(end) = &mut self.deadline {
            *end += elapsed;
        }
    }

    pub(crate) fn countdown(&self, now: f64) -> Option<(f64, f64)> {
        Some(((self.deadline? - now).max(0.), COUNTDOWN_SPEED))
    }

    pub(crate) fn expired_sprite(&self, now: f64) -> Option<usize> {
        self.sprite
            .filter(|_| self.deadline.is_some_and(|end| end <= now))
    }

    pub(crate) fn after_cast(&mut self, action: &str, summoned: bool, now: f64) -> bool {
        if action == AGLAEA_ULTIMATE {
            if self.sprite.is_some() {
                self.deadline = Some(now + 10_000. / COUNTDOWN_SPEED);
            }
            true
        } else {
            summoned
        }
    }

    // 攻击力、穿透和无视防御由衣匠动态继承，给主人加一次即可。
    pub(crate) fn attribute(
        &self,
        actor: usize,
        stat: Attribute,
        owner_alive: bool,
        base_speed: impl FnOnce() -> f64,
        speed: impl Fn(usize) -> f64,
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

    pub(crate) fn mark_on_attack(&mut self, actor: usize, action: &str, target: Option<usize>) {
        if self.owner == actor
            && self.sprite.is_some()
            && matches!(action, AGLAEA_BASIC | AGLAEA_ENHANCED_BASIC)
        {
            self.mark = target;
        }
    }

    pub(crate) fn after_attack_group(
        &self,
        actor: usize,
        action: &str,
        targets: &[usize],
    ) -> Option<AttackGroupOutcome> {
        if self.sprite.is_none()
            || !self.member(actor)
            || !matches!(
                action,
                AGLAEA_BASIC | AGLAEA_ENHANCED_BASIC | GARMENTMAKER_SKILL
            )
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
            thread: marked.filter(|_| own),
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
    pub(crate) fn stack_after_group(&mut self, group: &AttackGroupOutcome) -> Option<usize> {
        let sprite = self.sprite.filter(|_| group.stack)?;
        let cap = self.stack_cap();
        self.speed_stacks = (self.speed_stacks + 1).min(cap);
        Some(sprite)
    }

    pub(crate) fn pair_bonus(
        &self,
        actor: usize,
        action: &str,
        speed: impl FnOnce() -> f64,
        extra: impl FnOnce() -> f64,
    ) -> Option<f64> {
        if action != AGLAEA_ENHANCED_BASIC || !self.member(actor) || !self.supreme() {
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

    pub(crate) fn sprite_energy(&self, actor: usize, action: &str) -> Option<f64> {
        (self.sprite == Some(actor) && action == GARMENTMAKER_SKILL).then_some(10.)
    }
}
