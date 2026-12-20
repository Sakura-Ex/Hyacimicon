use crate::RunState;
use battle_core::model::SvarogBuild;

/// 4.7 独有羁绊 300502。只记录实际选择，保留各级改装和重复战备升级。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SvarogProgress {
    pub pending: usize,
    pub enhancements: Vec<u32>,
    pub active: bool,
    pub entered_nodes: usize,
}

impl RunState {
    pub fn svarog_progress(&self) -> &SvarogProgress {
        &self.traits.svarog
    }

    pub(super) fn sync_svarog(&mut self) {
        let active = self
            .catalog()
            .s2_character(110702)
            .is_some_and(|character| self.character_is_fielded(character));
        let progress = &mut self.traits.svarog;
        progress.active = active;
        if active && progress.pending == 0 && progress.enhancements.is_empty() {
            progress.pending = 1;
        }
    }

    pub(crate) fn enter_svarog_node(&mut self) {
        let progress = &mut self.traits.svarog;
        if progress.active {
            progress.entered_nodes += 1;
            let nodes = progress.entered_nodes;
            if nodes <= 3 || nodes % 2 == 1 {
                progress.pending += 1;
            }
        }
    }

    /// 输入已确认的改装选项。费用和次数按 GridFightClaraEnhance 结算。
    pub fn choose_svarog_enhancement(&mut self, id: u32) -> Result<(), String> {
        let progress = &mut self.traits.svarog;
        if !progress.active || progress.pending == 0 {
            return Err("no available Svarog enhancement".into());
        }
        let mut build = SvarogBuild {
            enhancements: progress.enhancements.clone(),
        };
        build.enhancements.push(id);
        build.validate()?;
        if matches!(id, 1002 | 1003 | 2002 | 2003 | 3002..=3004) && !build.has(id - 1) {
            return Err(format!(
                "missing previous level for Svarog enhancement {id}"
            ));
        }
        let cost = match id {
            1002 | 1004 | 1006 | 2002 | 2005 => 1,
            1005 | 2004 | 2006 | 3005..=3009 => 2,
            1003 | 2003 => 3,
            _ => 0,
        };
        self.coins = self.coins.checked_sub(cost).ok_or("not enough coins")?;
        progress.enhancements = build.enhancements;
        progress.pending -= 1;
        if id == 5001 {
            progress.pending += 5;
        }
        Ok(())
    }

    pub(crate) fn merge_svarog(&self, build: &mut SvarogBuild) -> Result<(), String> {
        let progress = self.svarog_progress();
        if !progress.active || progress.enhancements.is_empty() {
            return Ok(());
        }
        build.validate()?;
        // 手填配置和运营记录可能描述同一次改装。战备升级取两者次数的较大值。
        let mut manual = build.enhancements.iter().filter(|&&id| id == 4001).count();
        for &id in &progress.enhancements {
            if id == 4001 && manual > 0 {
                manual -= 1;
            } else if id == 4001 || !build.has(id) {
                build.enhancements.push(id);
            }
        }
        Ok(())
    }
}
