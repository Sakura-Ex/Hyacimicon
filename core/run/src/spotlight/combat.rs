//! 签发名单时展开主角战斗参数。
use super::catalog::Rule;
use crate::{RunState, UnitId};
impl super::SpotlightRecord {
    pub(crate) fn node_lucky_damage(&self, node: crate::route::NodeKind) -> u16 {
        use crate::route::NodeKind;
        if self.rule() == Rule::Usurper && matches!(node, NodeKind::Encounter | NodeKind::Boss) {
            35
        } else {
            0
        }
    }
    pub(crate) fn challenge_power(&self, difficulty: u64) -> u16 {
        if self.rule() != Rule::Challenge {
            return 0;
        }
        let factor = match difficulty {
            0..60 => 1,
            60..120 => 2,
            120..160 => 4,
            _ => 8,
        };
        (difficulty / 10)
            .saturating_mul(5 * factor)
            .min(u64::from(u16::MAX)) as u16
    }
}
impl RunState {
    pub(crate) fn holder_spotlight(&self, id: UnitId) -> Option<&super::SpotlightRecord> {
        self.active_lights().find(|r| r.target.matches(id, self))
    }

    pub(crate) fn battle_spotlight(
        &self,
        id: UnitId,
        r: &super::SpotlightRecord,
    ) -> Option<super::SpotlightPayload> {
        use super::{BattleSpotlight::*, SpotlightImplant, TicketPrize};
        let ch = self.unit(id).character;

        let rule = match r.rule() {
            Rule::Soul => SoulStrike { percent: 50 },
            Rule::Eye => WindEye { max_hp_percent: 60 },
            Rule::Savior => Savior,
            Rule::SitUps => SitUps {
                below_percent: 30,
                damage_per_trigger: 30,
                limit: 3,
            },
            Rule::LuckyHero => LuckyHero,
            Rule::Gravity => Gravity {
                action_value: 10,
                limit: 3,
            },
            Rule::Boots => Boots {
                implant: SpotlightImplant::AntiGravityBoots,
                speed_per_turn: 12,
            },
            Rule::SunStride => SunStride {
                interval: 7,
                advance: 100,
            },
            Rule::DrySea => NoEnergyRecovery,
            Rule::Motivator => Motivator {
                damage_per_action: 3,
                limit: 99,
            },
            Rule::Guardian => Guardian {
                front_share: if self.front().contains(&Some(id)) {
                    30
                } else {
                    0
                },
                ignore_own_death_penalty: true,
            },
            Rule::SpeedExpert => SpeedExpert { amplification: 40 },
            Rule::Torch => Torch,
            Rule::Stimulant => Stimulant {
                damage: 40,
                stackable: false,
            },
            Rule::Reaper => Reaper { below_percent: 12 },
            Rule::Apprentice => Apprentice {
                mentor: self.spotlight_mentor(id),
            },
            Rule::JointFollowUp if self.can_follow_up(id) => JointFollowUp {
                chance: 15,
                advance: 100,
                ko_multiplier: if self.spotlight_tier(Rule::JointFollowUp) >= 2 {
                    2
                } else {
                    1
                },
            },
            Rule::Fragile => FragileKiller {
                vulnerability: 40,
                team_damage_vs_weak: 20,
            },
            Rule::Weak => {
                let amount = 7 * self.character_cost(ch);
                WeakHunter {
                    weakness: amount,
                    vulnerability_vs_fragile: amount,
                }
            }
            Rule::Inspire => Inspire {
                front_power: 70,
                damage_reduction: 20,
                turns: 2,
            },
            Rule::Fast => OpeningUltimate,
            Rule::Knife => Collector(SpotlightImplant::StarBlade),
            Rule::Pistol => Collector(SpotlightImplant::OrbitalCannon),
            Rule::Ticket => SkillLottery {
                implant: SpotlightImplant::SkillTicket,
                prizes: [
                    (70, TicketPrize::BasicAndSkillDamage(8)),
                    (22, TicketPrize::BasicAndSkillDamage(20)),
                    (
                        6,
                        TicketPrize::ExtraTurns {
                            points: 2,
                            turns: 1,
                        },
                    ),
                    (2, TicketPrize::Gold(1)),
                ],
            },
            Rule::Fire => UltimateFire {
                first: 5,
                additional_per_cast: 1,
                attack_percent: 500,
            },
            Rule::Frost => Frost {
                threshold: 1000,
                damage: 600,
                threshold_step: 500,
                damage_step: 300,
            },
            Rule::Party => AhaMoment { punchlines: 50 },
            Rule::Memory => Memosprite {
                power_per_summon: 20,
                team_summons: false,
            },
            Rule::Break => Breaker {
                efficiency: 40,
                damage_per_break: 4,
                limit: 20,
            },
            Rule::Combo => BasicCombo {
                combo_chance: 10,
                stack_combo: true,
                speed: 8,
                damage: 8,
                limit: 99,
                prefer_basic: true,
            },
            Rule::Poison => Deconstruction { true_damage: 32 },
            Rule::Turbo => Turbo,
            Rule::FrontExpert => FrontExpert,
            Rule::BackExpert => BackExpert,
            _ => return None,
        };
        Some(super::SpotlightPayload {
            source: r.selected.key(),
            holder: id,
            rule,
        })
    }
}
