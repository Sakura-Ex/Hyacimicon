//! 两枚常规光环和唱名的额外光环。历史中保留被替换时的最终进度，当前槽位按索引引用同一份记录。
use super::*;
#[derive(Clone, Debug, Default)]
pub struct Book {
    rules: Option<SpotlightRules>,
    // 指向唯一的进度记录，保持选择顺序。覆盖只停用效果，替换才移除旧索引。
    current: [Option<usize>; 3],
    // 额外槽位随重选继承，人数不足时保留记录和进度。
    moon: Option<usize>,
    dormant: bool,
    claimed: u8,
    pub(super) history: Vec<SpotlightRecord>,
    spent: bool,
    changes: u32,
    pub(super) free_refreshes: u32,
    pub(super) pending: Vec<EffectHandle>,
    pub(super) blue_stars: Vec<(EffectHandle, crate::CharacterId)>,
}

impl SpotlightMode {
    /// 主动重选可以放弃，成功打开时扣除一次通用机会。
    pub(crate) fn is_voluntary(self) -> bool {
        matches!(self, Self::Recast | Self::Reselect(_))
    }

    pub(super) fn replacing(self) -> Option<EffectHandle> {
        match self {
            Self::Boss | Self::Moon | Self::Recast => None,
            Self::Promotion(h) | Self::Defeat(h) | Self::Reselect(h) => Some(h),
        }
    }
}
impl RunState {
    /// 配置前两位面的光环选择。光环环境默认开启，首次展示前可指定解锁。重复设置返回 false，保留本局历史和解锁配置。
    /// 未启用的对照局沿用普通备战流程。
    pub fn enable_spotlights(&mut self, rules: SpotlightRules) -> bool {
        if self.spotlights.rules.is_some() {
            return false;
        }
        self.spotlights.rules = Some(rules);
        true
    }

    // 在旧记录仍可查询时撤销关联的羁绊、改件及牌库锁定，再切换当前光环位。
    pub(super) fn install_spotlight(
        &mut self,
        mode: SpotlightMode,
        selected: SpotlightOption,
        target: MemberTarget,
        plane: u8,
    ) -> Result<(), SpotlightError> {
        if let Some(old) = mode.replacing() {
            let original = self
                .spotlights
                .owned()
                .find(|r| r.handle == old)
                .ok_or(SpotlightError::InvalidTarget)?
                .target;
            self.retire_effect(old);
            if original != target {
                let restore = self
                    .spotlights
                    .owned()
                    .filter(|r| r.handle != old && r.target == original)
                    .map(|r| r.handle)
                    .last();
                if let Some(handle) = restore {
                    self.suppress_effect(handle, false);
                }
            }
        }
        let previous = self
            .spotlights
            .owned()
            .filter(|r| r.target == target && mode.replacing() != Some(r.handle))
            .map(|r| r.handle)
            .last();
        if let Some(handle) = previous {
            self.suppress_effect(handle, true);
        }
        let rule = selected.rule();
        let suit = (rule == catalog::Rule::Suit).then(|| self.items.allocate_suit());
        let handle = rule.bind(self, selected, target);
        self.spotlights.install(SpotlightRecord {
            mentor: None,
            retreat: None,
            rule,
            handle,
            plane,
            mode,
            target,
            selected,
            refresh_stacks: 0,
            progress: 0,
            suit,
        });
        self.sync_spotlight_effect(handle, true);
        Ok(())
    }

    pub(crate) fn sync_spotlight_effect(&mut self, handle: EffectHandle, active: bool) {
        self.sync_spotlight_membership(handle, active);
        if active {
            self.restore_spotlight_gear(handle);
        }
    }

    pub(crate) fn dismiss_spotlights(&mut self) {
        // 撤销时仍能由持有记录找回目标和羁绊。旧记录留在历史里供回放。
        let book = &self.spotlights;
        if book.rules.is_none() {
            return;
        }
        let refunds = book.ordinary_count();
        let handles = book
            .current
            .map(|entry| entry.map(|i| book.history[i].handle));
        for handle in handles.into_iter().flatten() {
            self.retire_effect(handle);
        }
        {
            let book = &mut self.spotlights;
            book.current = [None; 3];
            book.moon = None;
            book.dormant = false;
            book.pending.clear();
            book.blue_stars.clear();
        }
        self.spotlights.grant_credits(refunds, 0);
    }

    pub(crate) fn needs_spotlight(&self, node: RouteNode) -> bool {
        let env = self.environment().and_then(|env| env.spotlight());
        let due = match env {
            Some(Environment::Early) => matches!(
                node.key,
                crate::route::NodeId(1, 6) | crate::route::NodeId(2, 4)
            ),
            _ => node.kind == NodeKind::Boss && node.plane() <= 2,
        };
        due && (env.is_some() || self.spotlights.rules.is_some())
            && self.spotlights.claimed & (1 << node.plane()) == 0
    }

    pub(crate) fn sync_moon_spotlight(&mut self, enabled: bool) {
        let book = &self.spotlights;
        let Some(index) = book.moon else { return };
        if book.dormant != enabled {
            return;
        }
        let record = book.history[index];
        // 同目标只允许最新一枚生效。暂停和恢复时，变更绑定必须能读到相应的记录。
        let other = book
            .current
            .into_iter()
            .flatten()
            .rfind(|&i| i != index && book.history[i].target == record.target);
        let earlier = other.filter(|&i| i < index).map(|i| book.history[i].handle);
        if !enabled {
            self.suppress_effect(record.handle, true);
        } else if let Some(h) = earlier {
            self.suppress_effect(h, true);
        }
        self.spotlights.dormant = !enabled;
        if enabled && other.is_none_or(|i| i < index) {
            self.suppress_effect(record.handle, false);
        } else if !enabled && let Some(h) = earlier {
            self.suppress_effect(h, false);
        }
    }

    pub(crate) fn spotlight_difficulty(&self) -> i16 {
        // 包含提前登场等在茶歇前取得的光环，保留原始历史。
        if self.companion.hacked_spotlights() {
            return 0;
        }

        self.spotlights
            .owned()
            .map(|r| i16::from(r.selected.difficulty))
            .sum()
    }

    /// 每轮光环刷新价格，提前开放和购买环境沿用本局的实际规则。
    pub(crate) fn spotlight_price(&self) -> RefreshPrice {
        if self.environment().and_then(|env| env.spotlight()) == Some(Environment::Purchase) {
            RefreshPrice::Tiered {
                count: 6,
                initial: 0,
                later: 1,
            }
        } else {
            RefreshPrice::Tiered {
                count: if self.spotlights.rules.is_some_and(|r| r.extended_discount) {
                    8
                } else {
                    6
                },
                initial: 1,
                later: 2,
            }
        }
    }

    pub(super) fn active_lights(&self) -> impl Iterator<Item = &SpotlightRecord> {
        self.spotlights
            .owned()
            .filter(|r| self.effects.active(r.handle))
    }

    pub(crate) fn holder_spotlight(&self, id: UnitId) -> Option<&super::SpotlightRecord> {
        self.active_lights().find(|r| r.target.matches(id, self))
    }
}

impl Book {
    fn ordinary_count(&self) -> u8 {
        self.current.iter().flatten().count() as u8 - u8::from(self.moon.is_some())
    }

    pub(super) fn visible(&self) -> [Option<usize>; 3] {
        self.current.map(|entry| {
            if self.dormant && entry == self.moon {
                None
            } else {
                entry
            }
        })
    }

    pub(super) fn standard_reselection(&self, plane: u8) -> bool {
        plane == 2 && self.rules.is_some_and(|r| r.reselection) && !self.spent
    }

    pub(super) fn install(&mut self, record: SpotlightRecord) {
        let mut moon = record.mode == SpotlightMode::Moon;
        if let Some(handle) = record.mode.replacing() {
            self.pending.retain(|&h| h != handle);
            self.blue_stars.retain(|&(h, _)| h != handle);
            let old = self
                .current
                .iter()
                .position(|v| v.is_some_and(|i| self.history[i].handle == handle))
                .expect("replaced spotlight is current");
            moon = self.current[old] == self.moon;
            self.current[old..].rotate_left(1);
            self.current[2] = None;
        } else if record.mode == SpotlightMode::Boss {
            self.claimed |= 1 << record.plane;
        }
        let slot = self
            .current
            .iter()
            .position(Option::is_none)
            .expect("spotlight slot");
        self.current[slot] = Some(self.history.len());
        if moon {
            self.moon = self.current[slot];
            self.dormant = false;
        }
        self.history.push(record);
    }

    /// 按确认顺序保留所有光环。撤销或替换保留旧记录，取消菜单不增加记录。
    pub fn history(&self) -> &[SpotlightRecord] {
        &self.history
    }

    /// 同一角色的两枚光环都贡献难度，只有最后一枚提供成员加成。
    pub fn owned(&self) -> impl Iterator<Item = &SpotlightRecord> {
        self.current_indices().map(|i| &self.history[i])
    }

    /// 唱名授予的额外光环。人数不足时记录保留，暂不计入持有和难度。
    pub fn moon(&self) -> Option<&SpotlightRecord> {
        self.history.get(self.moon?)
    }

    /// 跨轮保留的免费刷新次数。每轮先用环境提供的免费次数。
    pub fn free_refreshes(&self) -> u32 {
        self.free_refreshes
    }

    /// 可跨轮补位或重选的次数，第二位面的账号机会另计。
    pub fn extra_changes(&self) -> u32 {
        self.changes
    }

    /// 已解锁的常规空位数。补位还需一次重选机会。
    pub fn vacancies(&self) -> u8 {
        (self.claimed.count_ones() as u8).saturating_sub(self.ordinary_count())
    }

    pub(crate) fn grant_credits(&mut self, changes: u8, refreshes: u8) {
        self.rules.get_or_insert_default();
        self.changes = self.changes.saturating_add(changes.into());
        self.free_refreshes = self.free_refreshes.saturating_add(refreshes.into());
    }

    pub(super) fn begin_round(&mut self, mode: SpotlightMode, plane: u8) -> SpotlightRules {
        let rules = *self.rules.get_or_insert_default();
        if mode.is_voluntary() {
            if self.standard_reselection(plane) {
                self.spent = true;
            } else {
                self.changes = self.changes.saturating_sub(1);
            }
        }
        rules
    }

    pub(super) fn queue_reselection(&mut self, handle: EffectHandle) {
        if !self.pending.contains(&handle) {
            self.pending.push(handle);
        }
    }

    pub(super) fn current_indices(&self) -> impl Iterator<Item = usize> + use<> {
        self.visible().into_iter().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Position, Unit, simulation::s2_fixture, traits::MoonRoute};

    #[test]
    fn third_slot_tracks_replacement_cover_and_dismissal() {
        let mut run = s2_fixture();
        let faction = run.catalog().s2_trait(100302).unwrap();
        for i in 0..7 {
            let character = run.catalog().character_id(1, i);
            run.add_extra_trait(character, faction);
            let id = run.insert_unit(Unit {
                character,
                stars: 1,
            });
            run.set_position(Position::Field(i), Some(id)).unwrap();
        }
        run.enable_spotlights(SpotlightRules::default());
        run.enable_moon_game(MoonRoute::Calling);
        let install = |run: &mut RunState, mode, slot, plane| {
            let character = run.catalog().character_id(1, slot);
            run.install_spotlight(
                mode,
                SpotlightOption::s2(100100).unwrap(),
                MemberTarget::Character(character),
                plane,
            )
            .unwrap();
            run.spotlights.history().last().unwrap().handle
        };
        let one = install(&mut run, SpotlightMode::Boss, 0, 1);
        let moon = install(&mut run, SpotlightMode::Moon, 1, 1);
        let two = install(&mut run, SpotlightMode::Boss, 2, 2);
        run.spotlight_shop_refresh();
        assert_eq!(
            run.spotlights
                .owned()
                .filter(|rec| rec.refresh_stacks == 1)
                .count(),
            3
        );
        assert_eq!(run.spotlights.vacancies(), 0);
        let new = install(&mut run, SpotlightMode::Reselect(moon), 0, 2);
        assert_eq!(run.spotlights.moon().unwrap().handle, new);
        assert!(!run.effects.active(one));
        run.sync_moon_spotlight(false);
        assert!(run.effects.active(one) && run.effects.active(two));
        assert_eq!(run.spotlights.owned().count(), 2);
        run.sync_moon_spotlight(true);
        assert!(!run.effects.active(one));
        assert!(run.effects.active(new));
        let later = install(&mut run, SpotlightMode::Reselect(two), 0, 2);
        for active in [false, true] {
            run.sync_moon_spotlight(active);
            assert!(run.effects.active(later));
            assert!(!run.effects.active(new));
        }
        run.dismiss_spotlights();
        assert_eq!(run.spotlights.vacancies(), 2);
        assert_eq!(run.spotlights.extra_changes(), 2);
        assert_eq!(run.spotlights.owned().count(), 0);
        assert!(run.spotlights.moon().is_none());
    }
}
