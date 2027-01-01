use crate::{RunState, board::EnhancementId, generated_run_catalog::enhancement};

/// 4.8 独有羁绊 300502。只记录实际选择，保留各级改装和重复战备升级。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SvarogProgress {
    // None 为逐项回放，Some([]) 等待下一组可见选项。
    choices: Option<Vec<EnhancementId>>,
    pub pending: usize,
    pub enhancements: Vec<u32>,
    pub active: bool,
    pub entered_nodes: usize,
}

impl SvarogProgress {
    fn can_upgrade(&self, id: EnhancementId) -> bool {
        let id = id.number();
        (id == BASIC || !self.enhancements.contains(&id))
            && (!matches!(id, 1002 | 1003 | 2002 | 2003 | 3002..=3004)
                || self.enhancements.contains(&(id - 1)))
    }

    fn can_open(&self) -> bool {
        self.active && self.pending > 0 && self.choices.as_ref().is_none_or(Vec::is_empty)
    }
}

#[derive(Debug)]
enum UpgradeError {
    Unavailable,
    NotOffered,
    Unknown,
    InvalidLevel,
    InsufficientCoins,
}

// GridFightClaraEnhance。三条路线分别对应反击、导弹和响指。
const OPENING: [u32; 3] = [1001, 2001, 3001];
const BASIC: u32 = 4001;
const ULTIMATE: u32 = 5001;

fn draw_svarog(
    progress: &SvarogProgress,
    three_star: bool,
    below: crate::effect::Draw<'_>,
) -> Vec<EnhancementId> {
    if progress.enhancements.is_empty() {
        return OPENING.map(EnhancementId).to_vec();
    }
    let mut candidates: Vec<_> = (1001..=1006)
        .chain(2001..=2006)
        .chain(3001..=3009)
        .map(EnhancementId)
        .filter(|&id| progress.can_upgrade(id))
        .map(|id| {
            let matching = progress
                .enhancements
                .iter()
                .any(|&old| old / 1000 == id.0 / 1000);
            (id, if matching { 2usize } else { 1 })
        })
        .collect();
    let mut offers = Vec::with_capacity(4);
    // 试算同色权重翻倍。天命模组限定三星，战备升级可反复获取。
    if three_star && progress.can_upgrade(EnhancementId(ULTIMATE)) {
        offers.push(EnhancementId(ULTIMATE));
    }
    while offers.len() < 3 && !candidates.is_empty() {
        let weights = candidates.iter().map(|item| item.1);
        let size = weights.clone().sum::<usize>();
        let index = crate::sampling::weighted_position(weights, below(size));
        offers.push(candidates.remove(index).0);
    }
    offers.push(EnhancementId(BASIC));
    offers
}

impl super::Traits {
    pub fn svarog_progress(&self) -> &SvarogProgress {
        &self.svarog
    }

    pub(crate) fn enter_svarog_node(&mut self) {
        let progress = &mut self.svarog;
        if progress.active {
            progress.entered_nodes = progress.entered_nodes.saturating_add(1);
            let nodes = progress.entered_nodes;
            if nodes <= 3 || nodes % 2 == 1 {
                progress.pending = progress.pending.saturating_add(1);
            }
        }
    }

    /// 当前展示的改装。下阵时隐藏，重新上阵后继续原选择。
    pub fn svarog_choices(&self) -> &[EnhancementId] {
        let progress = self.svarog_progress();
        if progress.active {
            progress.choices.as_deref().unwrap_or_default()
        } else {
            &[]
        }
    }
}

impl RunState {
    pub(crate) fn open_svarog_offer(&mut self, below: crate::effect::Draw<'_>) {
        let three_star = self.board.fielded_units().any(|id| {
            let unit = self.unit(id);
            unit.stars == 3 && self.catalog.s2_role(unit.character) == Some(110702)
        });
        let progress = &mut self.traits.svarog;
        if progress.can_open() {
            progress.choices = Some(draw_svarog(progress, three_star, below));
        }
    }

    pub(crate) fn pick_svarog(&mut self, index: usize) -> bool {
        let Some(&id) = self.traits.svarog_choices().get(index) else {
            return false;
        };
        self.apply_svarog(id).is_ok()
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

    /// 查询当前候选是否可选，成功时返回所需金币。
    pub fn svarog_choice_cost(&self, id: EnhancementId) -> Result<u32, String> {
        if self.traits.svarog_progress().choices.is_none() {
            return Err("Svarog enhancement not offered".into());
        }
        self.svarog_purchase(id)
            .map(|p| p.0)
            .map_err(|err| format!("Svarog {id:?}: {err:?}"))
    }

    fn svarog_purchase(&self, id: EnhancementId) -> Result<(u32, usize), UpgradeError> {
        let progress = self.traits.svarog_progress();
        if !progress.active || progress.pending == 0 {
            return Err(UpgradeError::Unavailable);
        }
        if progress.choices.as_ref().is_some_and(|v| !v.contains(&id)) {
            return Err(UpgradeError::NotOffered);
        }
        let (cost, extra) = enhancement(id).ok_or(UpgradeError::Unknown)?;
        if !progress.can_upgrade(id) {
            return Err(UpgradeError::InvalidLevel);
        }
        if self.economy.coins() < cost {
            return Err(UpgradeError::InsufficientCoins);
        }
        let pending = progress
            .pending
            .saturating_sub(1)
            .saturating_add(extra as usize);
        Ok((cost, pending))
    }

    /// 从本次展示的候选中提交改装。每次成功后等待下一组候选。
    pub fn select_svarog_choice(&mut self, id: EnhancementId) -> Result<(), String> {
        if self.traits.svarog_progress().choices.is_none() {
            return Err("Svarog enhancement not offered".into());
        }
        self.choose_svarog_enhancement(id.0)
    }

    /// 回放已确认的改装编号。首次登记候选后，每次选择均需来自当前列表。
    pub fn choose_svarog_enhancement(&mut self, id: u32) -> Result<(), String> {
        self.apply_svarog(EnhancementId(id))
            .map_err(|err| format!("Svarog {id}: {err:?}"))
    }

    fn apply_svarog(&mut self, id: EnhancementId) -> Result<(), UpgradeError> {
        let (cost, pending) = self.svarog_purchase(id)?;
        self.pay_checked(cost);
        let progress = &mut self.traits.svarog;

        progress.enhancements.push(id.number());
        progress.pending = pending;
        if let Some(choices) = &mut progress.choices {
            choices.clear();
        }
        Ok(())
    }

    /// 登记当前一次改装界面上实际展示的编号，保持展示顺序。
    /// 有未完成的选择、空列表、未知编号或重复编号时保留原状。
    pub fn offer_svarog_enhancements(&mut self, ids: &[u32]) -> Result<(), String> {
        let progress = &mut self.traits.svarog;
        if !progress.can_open() || ids.is_empty() {
            return Err("cannot open Svarog choices".into());
        }
        let mut choices = Vec::new();
        for &raw in ids {
            let id = EnhancementId(raw);
            if enhancement(id).is_none() || choices.contains(&id) {
                return Err(format!("invalid Svarog offer {raw}"));
            }
            choices.push(id);
        }
        if !choices.iter().any(|&id| progress.can_upgrade(id)) {
            return Err("no eligible Svarog enhancement".into());
        }
        progress.choices = Some(choices);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Layout, Position, RunState, Unit,
        board::{CharacterCatalog, CharacterSpec},
    };
    fn setup() -> RunState {
        let mut catalog =
            CharacterCatalog::new([0, 0, 0, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        catalog.bind_s2_roles(&[110702]).unwrap();
        let character = catalog.character_id(5, 0);
        let mut run = RunState::empty(
            Layout {
                field: 1,
                bench: 1,
                offers: 5,
            },
            catalog.into(),
        );
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(unit)).unwrap();
        run
    }

    #[test]
    fn visible_choices_survive_rejections_and_benching() {
        let mut run = setup();
        for ids in [&[][..], &[1001, 1001], &[4001, 110702], &[1002, 2003]] {
            assert!(run.offer_svarog_enhancements(ids).is_err());
            assert!(run.traits.svarog_choices().is_empty());
        }
        run.offer_svarog_enhancements(&[1002, 1004]).unwrap();
        let choices = run.traits.svarog_choices().to_vec();
        assert_eq!(
            choices.iter().map(|id| id.number()).collect::<Vec<_>>(),
            [1002, 1004]
        );
        assert!(run.offer_svarog_enhancements(&[5001]).is_err());
        assert!(run.choose_svarog_enhancement(5001).is_err());
        assert!(run.choose_svarog_enhancement(1004).is_err());
        run.set_coins(2);
        assert!(run.choose_svarog_enhancement(1002).is_err());
        assert_eq!(run.economy.coins(), 2);
        assert_eq!(run.traits.svarog_progress().pending, 1);
        assert!(run.traits.svarog_progress().enhancements.is_empty());
        run.swap_positions(Position::Field(0), Position::Bench(0))
            .unwrap();
        assert!(run.traits.svarog_choices().is_empty());
        assert!(run.choose_svarog_enhancement(1004).is_err());
        run.swap_positions(Position::Bench(0), Position::Field(0))
            .unwrap();
        assert_eq!(run.traits.svarog_choices(), choices);
        assert_eq!(run.svarog_choice_cost(choices[1]), Ok(1));
        run.select_svarog_choice(choices[1]).unwrap();
        assert_eq!(run.economy.coins(), 1);
        assert_eq!(run.traits.svarog_progress().pending, 0);
        assert!(run.traits.svarog_choices().is_empty());
    }

    #[test]
    fn stale_selection_cannot_spend_another_chance() {
        let mut run = setup();
        run.offer_svarog_enhancements(&[5001, 4001]).unwrap();
        let stale = run.traits.svarog_choices()[1];
        run.choose_svarog_enhancement(5001).unwrap();
        assert!(run.select_svarog_choice(stale).is_err());
        assert!(run.offer_svarog_enhancements(&[5001, 1003]).is_err());
        assert!(run.choose_svarog_enhancement(4001).is_err());
        assert_eq!(run.traits.svarog_progress().pending, 5);
        run.offer_svarog_enhancements(&[4001]).unwrap();
        run.select_svarog_choice(run.traits.svarog_choices()[0])
            .unwrap();
        assert_eq!(run.traits.svarog_progress().pending, 4);
    }

    #[test]
    fn extra_choices_and_repeatable_upgrades() {
        let mut run = setup();
        run.choose_svarog_enhancement(5001).unwrap();
        assert_eq!(run.traits.svarog_progress().pending, 5);
        assert!(run.choose_svarog_enhancement(5001).is_err());
        run.set_coins(4);
        for id in [1001, 1002, 1003, 4001, 4001] {
            run.offer_svarog_enhancements(&[id]).unwrap();
            run.choose_svarog_enhancement(id).unwrap();
        }
        assert_eq!(run.economy.coins(), 0);
        assert_eq!(run.traits.svarog_progress().pending, 0);
        assert_eq!(
            run.traits.svarog_progress().enhancements,
            [5001, 1001, 1002, 1003, 4001, 4001]
        );
    }
}
