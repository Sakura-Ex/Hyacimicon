//! 杨叔开局道具、备战席和后台机器人。依据 4.8 GridFightPetPalEff 105001、105002、105005。
use super::RunState;
use crate::{effect::Draw, event::BattleOutcome, items::EquipmentLocation};

const SINGULARITY: u32 = 353005;

/// 坍缩奇点。实例号与装备栏和战斗名单中的装备对应，换穿保留增幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct Singularity {
    /// 这件坍缩奇点在本局装备列表中的实例编号。
    pub instance: u32,
    /// GridFightEquipment 的前六个参数使用同一个百分数，初始 10。
    pub bonus_percent: u16,
}

/// 105005 的常驻机器人。行动时对全体敌人造成火伤，并使本场累计伤害最高者立即行动。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RobotSupport {
    /// 后台机器人计算行动顺序所用的速度值。
    pub speed: u16,
    /// 相对基础伤害的百分数。
    pub fire_damage_percent: u16,
}

impl crate::board::Npc {
    /// 读取战斗名单中的机器人参数。定点发牌的两种机械支援没有这次战斗行动。
    pub fn robot_support(&self) -> Option<RobotSupport> {
        (self.npc_id == 204).then_some(RobotSupport {
            speed: 150,
            fire_damage_percent: 400,
        })
    }
}

impl super::State {
    /// 备战席上的黑洞乱流格，按零起始下标返回。下一次正式入场时转换该格的实际占用者。
    pub fn turbulent_bench(&self) -> Option<usize> {
        self.turbulent_bench
    }
}

impl RunState {
    pub(crate) fn start_welt(&mut self, draw: Draw<'_>) {
        match self.companion.effect() {
            105001 => {
                let instance = self.add_equipment(SINGULARITY);
                self.companion.singularity = Some(Singularity {
                    instance,
                    bonus_percent: 10,
                });
            }
            105002 => self.move_turbulence(draw),
            effect @ (105005..=105007) => {
                let npc = match effect {
                    105005 => 204,
                    105006 => 202,
                    _ => 203,
                };
                self.add_npc(npc, [None; 3]);
            }
            _ => {}
        }
    }

    pub(super) fn move_turbulence(&mut self, draw: Draw<'_>) {
        if self.companion.effect() != 105002 {
            return;
        }
        let len = self.board.bench().len();
        if let Some(i) = self.companion.turbulent_bench.take().filter(|&i| i < len) {
            self.reroll_bench(i..i + 1, &mut *draw);
        }
        // 暂按每个正式节点标一格，允许与上一节点相同。临时溢出区不参与。
        if len > 0 {
            self.companion.turbulent_bench = Some(draw(len));
        }
    }

    fn singularity_item(&self) -> Option<(Singularity, EquipmentLocation)> {
        let piece = self.companion.singularity?;
        self.items
            .equipment()
            .iter()
            .find(|e| e.instance_id == piece.instance && e.definition_id == SINGULARITY)
            .map(|e| (piece, e.location))
    }

    /// 本局的坍缩奇点及其当前属性增幅，含背包中和备战席上暂未生效的装备。
    pub fn singularity(&self) -> Option<Singularity> {
        self.singularity_item().map(|(piece, _)| piece)
    }

    pub(crate) fn battle_singularity(&self) -> Option<Singularity> {
        let (piece, EquipmentLocation::Equipped { unit, .. }) = self.singularity_item()? else {
            return None;
        };
        self.board.field().contains(&Some(unit)).then_some(piece)
    }

    pub(crate) fn settle_singularity(&mut self, outcome: BattleOutcome) {
        let Some(mut piece) = self.battle_singularity() else {
            return;
        };
        let value = piece.bonus_percent;
        piece.bonus_percent = match outcome {
            BattleOutcome::Perfect => value.saturating_add(2),
            BattleOutcome::Loss => value.saturating_sub(5),
            BattleOutcome::Win => value,
        };
        self.companion.singularity = Some(piece);
    }
}

#[cfg(test)]
mod tests;
