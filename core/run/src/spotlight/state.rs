//! 两枚常规光环和唱名的额外光环。历史中保留被替换时的最终进度，当前槽位按索引引用同一份记录。
use super::*;
#[derive(Clone, Debug, Default)]
pub(crate) struct Book {
    pub(super) rules: SpotlightRules,
    // 指向唯一的进度记录，保持选择顺序。覆盖只停用效果，替换才移除旧索引。
    current: [Option<usize>; 3],
    // 额外槽位随重选继承，人数不足时保留记录和进度。
    moon: Option<usize>,
    dormant: bool,
    claimed: u8,
    pub(super) history: Vec<SpotlightRecord>,
    pub(super) spent: bool,
    pub(super) changes: u32,
    pub(super) free_refreshes: u32,
    pub(super) pending: Vec<EffectHandle>,
    pub(super) blue_stars: Vec<(EffectHandle, crate::CharacterId)>,
}

impl SpotlightMode {
    /// 主动重选可以放弃，成功打开时扣除一次通用机会。
    pub(crate) fn is_voluntary(self) -> bool {
        matches!(self, Self::Recast | Self::Reselect(_))
    }

    pub(crate) fn replacing(self) -> Option<EffectHandle> {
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
        if self.spotlights.is_some() {
            return false;
        }
        self.spotlights = Some(Box::new(Book {
            rules,
            ..Book::default()
        }));
        true
    }

    pub(crate) fn grant_spotlight_credits(&mut self, changes: u8, refreshes: u8) {
        let book = self.spotlights.get_or_insert_default();
        book.changes = book.changes.saturating_add(changes.into());
        book.free_refreshes = book.free_refreshes.saturating_add(refreshes.into());
    }

    /// 投资发放、可跨轮使用的光环刷新次数。环境提供的当轮免费次数优先使用。
    pub fn free_spotlight_refreshes(&self) -> u32 {
        self.spotlights
            .as_ref()
            .map_or(0, |book| book.free_refreshes)
    }

    /// 投资发放的通用重选次数，可补空位或更换当前主角。第二位面的账号机会另计。
    pub fn extra_spotlight_changes(&self) -> u32 {
        self.spotlights.as_ref().map_or(0, |book| book.changes)
    }

    /// 已解锁且尚未填补的光环位。补位还需一次重选机会。
    pub fn spotlight_vacancies(&self) -> u8 {
        self.spotlights.as_ref().map_or(0, |book| {
            let unlocked = book.claimed.count_ones() as u8;
            unlocked.saturating_sub(book.ordinary_count())
        })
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
                .owned_spotlights()
                .find(|r| r.handle == old)
                .ok_or(SpotlightError::InvalidTarget)?
                .target;
            self.retire_spotlight(old);
            if original != target {
                let restore = self
                    .owned_spotlights()
                    .filter(|r| r.handle != old && r.target == original)
                    .map(|r| r.handle)
                    .last();
                if let Some(handle) = restore {
                    self.suppress_effect(handle, false);
                }
            }
        }
        let previous = self
            .owned_spotlights()
            .filter(|r| r.target == target && mode.replacing() != Some(r.handle))
            .map(|r| r.handle)
            .last();
        if let Some(handle) = previous {
            self.suppress_effect(handle, true);
        }
        let rule = selected.rule();
        let suit = (rule == catalog::Rule::Suit).then(|| self.allocate_suit());
        let handle = self.bind_spotlight(selected, rule, target);
        self.spotlights
            .as_mut()
            .expect("已开启的光环待选保留本局规则")
            .install(SpotlightRecord {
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

    fn retire_spotlight(&mut self, handle: EffectHandle) {
        self.release_retreat(handle);
        self.retire_effect(handle);
    }

    // 暂停的唱名光环仍占据原槽位，闭关中的原卡和商店锁定随槽位保留。
    pub(super) fn occupied_spotlights(&self) -> impl Iterator<Item = &SpotlightRecord> {
        self.spotlights.iter().flat_map(|book| {
            book.current
                .into_iter()
                .flatten()
                .map(|index| &book.history[index])
        })
    }

    pub(crate) fn dismiss_spotlights(&mut self) {
        // 撤销时仍能由持有记录找回目标和羁绊。旧记录留在历史里供回放。
        let Some(book) = &self.spotlights else {
            return;
        };
        let refunds = book.ordinary_count();
        let handles = book
            .current
            .map(|entry| entry.map(|i| book.history[i].handle));
        for handle in handles.into_iter().flatten() {
            self.retire_spotlight(handle);
        }
        if let Some(book) = &mut self.spotlights {
            book.current = [None; 3];
            book.moon = None;
            book.dormant = false;
            book.pending.clear();
            book.blue_stars.clear();
        }
        self.grant_spotlight_credits(refunds, 0);
    }

    /// 按确认顺序读取光环及难度记录。取消重选不会增加记录。
    pub fn spotlight_history(&self) -> &[SpotlightRecord] {
        self.spotlights.as_ref().map_or(&[], |s| &s.history)
    }

    pub(crate) fn needs_spotlight(&self, node: RouteNode) -> bool {
        let env = self.spotlight_environment();
        let due = match env {
            Some(Environment::Early) => matches!(
                node.key,
                crate::route::NodeId(1, 6) | crate::route::NodeId(2, 4)
            ),
            _ => node.kind == NodeKind::Boss && node.plane() <= 2,
        };
        due && (env.is_some() || self.spotlights.is_some())
            && self
                .spotlights
                .as_ref()
                .is_none_or(|book| book.claimed & (1 << node.plane()) == 0)
    }

    /// 当前持有的光环。同一角色可持有两枚并分别贡献难度，只有后一枚提供成员加成。
    /// 重选成功会移除指定的旧光环，完整选择记录可通过 [Self::spotlight_history] 查询。
    pub fn owned_spotlights(&self) -> impl Iterator<Item = &SpotlightRecord> {
        self.spotlights.iter().flat_map(|book| {
            book.visible()
                .into_iter()
                .flatten()
                .map(|index| &book.history[index])
        })
    }

    /// 唱名授予的额外光环。人数不足时记录保留，暂不计入持有和难度。
    pub fn moon_spotlight(&self) -> Option<&SpotlightRecord> {
        let book = self.spotlights.as_ref()?;
        book.history.get(book.moon?)
    }

    // 返回额外槽是否实际切换，避免在无变化的决策中重复试算资格。
    pub(crate) fn sync_moon_spotlight(&mut self, enabled: bool) -> bool {
        let Some(book) = &self.spotlights else {
            return false;
        };
        let Some(index) = book.moon else { return false };
        if book.dormant != enabled {
            return false;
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
        self.spotlights.as_mut().unwrap().dormant = !enabled;
        if enabled && other.is_none_or(|i| i < index) {
            self.suppress_effect(record.handle, false);
        } else if !enabled && let Some(h) = earlier {
            self.suppress_effect(h, false);
        }
        true
    }

    /// 11100101 的强力光环暂按 GridFightSpotLight.EnemyDiffLvAdd 非零识别。
    pub(crate) fn hacked_spotlights(&self) -> bool {
        self.chosen_tea_event() == Some(crate::companion::CompanionEffectId(111001))
    }

    pub(crate) fn spotlight_difficulty(&self) -> i16 {
        // 包含提前登场等在茶歇前取得的光环，保留原始历史。
        if self.hacked_spotlights() {
            return 0;
        }

        self.owned_spotlights()
            .map(|r| i16::from(r.selected.difficulty))
            .sum()
    }
}

impl Book {
    fn ordinary_count(&self) -> u8 {
        self.current.iter().flatten().count() as u8 - u8::from(self.moon.is_some())
    }

    fn visible(&self) -> [Option<usize>; 3] {
        self.current.map(|entry| {
            if self.dormant && entry == self.moon {
                None
            } else {
                entry
            }
        })
    }

    pub(super) fn standard_reselection(&self, plane: u8) -> bool {
        plane == 2 && self.rules.reselection && !self.spent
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
}

impl RunState {
    pub(super) fn current_indices(&self) -> impl Iterator<Item = usize> + use<> {
        self.spotlights
            .as_deref()
            .map_or([None; 3], Book::visible)
            .into_iter()
            .flatten()
    }
    pub(super) fn active_lights(&self) -> impl Iterator<Item = &SpotlightRecord> {
        self.owned_spotlights()
            .filter(|r| self.effect_active(r.handle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MoonRoute, Position, Unit, simulation::s2_fixture};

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
            run.spotlight_history().last().unwrap().handle
        };
        let one = install(&mut run, SpotlightMode::Boss, 0, 1);
        let moon = install(&mut run, SpotlightMode::Moon, 1, 1);
        let two = install(&mut run, SpotlightMode::Boss, 2, 2);
        run.spotlight_shop_refresh();
        assert_eq!(
            run.owned_spotlights()
                .filter(|rec| rec.refresh_stacks == 1)
                .count(),
            3
        );
        assert_eq!(run.spotlight_vacancies(), 0);
        let new = install(&mut run, SpotlightMode::Reselect(moon), 0, 2);
        assert_eq!(run.moon_spotlight().unwrap().handle, new);
        assert!(!run.effect_active(one));
        run.sync_moon_spotlight(false);
        assert!(run.effect_active(one) && run.effect_active(two));
        assert_eq!(run.owned_spotlights().count(), 2);
        run.sync_moon_spotlight(true);
        assert!(!run.effect_active(one));
        assert!(run.effect_active(new));
        let later = install(&mut run, SpotlightMode::Reselect(two), 0, 2);
        for active in [false, true] {
            run.sync_moon_spotlight(active);
            assert!(run.effect_active(later));
            assert!(!run.effect_active(new));
        }
        run.dismiss_spotlights();
        assert_eq!(run.spotlight_vacancies(), 2);
        assert_eq!(run.extra_spotlight_changes(), 2);
        assert_eq!(run.owned_spotlights().count(), 0);
        assert!(run.moon_spotlight().is_none());
    }
}
