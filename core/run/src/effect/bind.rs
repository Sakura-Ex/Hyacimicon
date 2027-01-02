//! 选择时把静态声明编译为定价、结算和事件所需的字段。局面分支共享已编译的规则。
use super::*;

impl Bindings {
    pub(super) fn compile(
        &mut self,
        record: EffectRecord,
        effect: Effect,
        mut counter: impl FnMut(u32) -> Variable,
    ) {
        // 停用期间仍要清理到期的位面次数，发放与消费只允许生效中的来源。
        if !record.active && !matches!(effect, Effect::On(Trigger::PlaneRefreshes { .. })) {
            return;
        }
        match effect {
            Effect::On(trigger) => self.listen(record, trigger, &mut counter),
            Effect::Modify(rule) => self.modify(rule),
            Effect::Replace(rule) => self.replace_rule(rule, &mut counter),
            _ => unreachable!("持续规则仅登记事件、修正和替换"),
        }
    }
    fn listen(
        &mut self,
        record: EffectRecord,
        rule: Trigger,
        counter: &mut impl FnMut(u32) -> Variable,
    ) {
        use Trigger::*;
        let Bindings {
            shop,
            node,
            modifiers: m,
            triggers: t,
        } = self;
        match rule {
            RetainParticipants => t.retain_participants = true,
            Enter(kind, reward) => t.node_entry.push((kind, reward)),
            Participated(target, reward) => t.participation.push((target, reward)),
            Income { gold, entries } => t.income.push((gold, entries.map(|n| counter(n.into())))),
            RecurringRecruit {
                character,
                after_supply,
            } => {
                t.recurring_recruits.push(character);
                t.after_supply
                    .extend(std::iter::repeat_n(character, usize::from(after_supply)));
            }
            ManualRefresh(rule) => t.refresh_goals.push(refresh::Goal {
                rule,
                source: record.source,
                left: counter(rule.count.into()),
            }),
            PlaneRefreshes { grants, policy } => t.plane_credits.push(refresh::PlaneCredits {
                active: record.active,
                grants,
                policy,
                remaining: counter(0),
            }),
            PlaneItems(plane, reward) => t.plane_items.push((plane, reward)),
            StreakEquipment { wins, item } => t.streak_equipment.push((wins, item, counter(1))),
            NewHire => t.new_hires = t.new_hires.saturating_add(1),
            SpotlightRefresh(rolls) => {
                shop.spotlight_rolls = shop.spotlight_rolls.saturating_add(rolls.into())
            }
            ThreeStarGold(gold) => {
                t.three_star_gold = t.three_star_gold.saturating_add(gold.into())
            }
            PromotionPair {
                cost,
                stars,
                reward,
            } => t.promotion_pair.push((cost, stars, reward, counter(1))),
            LevelEntryXp {
                minimum,
                entries,
                xp,
            } => t.level_entry.push((minimum, xp, counter(entries.into()))),
            Entry(action) => t.enter.push(action),
            EntryXp(test, xp) => t.entry_xp.push((test, xp)),
            Reported(r) => t.on_stats(r),
            NextBoss(reward) => t.next_boss.push((reward, counter(1))),
            Complete(kind, reward) => t.complete.push((kind, reward)),
            AfterNodes(..)
            | LevelEquipment(..)
            | LevelGold { .. }
            | NextRewardCrystal(_)
            | ExpireRefreshes(_)
            | ExpireEmployees => {}
            FollowingEntries(nodes, reward) => {
                t.following_entries.push((counter(nodes.into()), reward))
            }
            GuestPeppy(nodes) => t.guest_peppy = Some(counter(nodes.into())),
            AfterEntries(nodes, reward) => t.after_entries.push((counter(nodes.into()), 0, reward)),
            EveryEntries(nodes, reward) => {
                t.after_entries.push((counter(nodes.into()), nodes, reward))
            }
            FinalSupplyGold(gold) => m.supply_gold = m.supply_gold.saturating_add(u32::from(gold)),
            BossGold(gold) => m.boss_gold = m.boss_gold.saturating_add(u32::from(gold)),
            PlaneReward { xp, rolls } => {
                m.plane_xp = m.plane_xp.saturating_add(xp);
                m.plane_rolls = m.plane_rolls.saturating_add(rolls);
            }
            DuplicateGold(gold) => {
                m.duplicate_gold = m.duplicate_gold.saturating_add(u32::from(gold))
            }
            Craft(rolls) => m.craft_refresh = m.craft_refresh.saturating_add(u32::from(rolls)),
            OwnedCopies {
                copies,
                item,
                count,
            } => {
                t.ownership.push((copies, item, count, counter(0)));
            }
            UpgradeNextInvestment => t.quality_upgrade = Some(counter(1)),
            ProgressiveTraits { initial, rewards } => {
                t.progressive_traits = Some((initial, rewards, counter(0)))
            }
            TraitGoal { minimum, reward } => t.trait_goal.push((minimum, reward, counter(0))),
            PowerGoal { power, gold } => t.power.push((power, gold, counter(0))),
            HealthLoss { every, gold, items } => t.loss.push(triggers::LossReward {
                remainder: counter(0),
                every,
                gold,
                items,
            }),
            PurchaseRebate { cost, every, gold } => t.purchase.push(triggers::Rebate {
                cost,
                every,
                gold,
                progress: counter(0),
            }),
            FirstPurchaseXp(xp) => t.first.push((xp, counter(0))),
            RefreshTier { every, first, cost } => t.refresh.push((
                counter(0),
                every,
                first,
                cost.map(|n| crate::board::CharacterCost::new(n).expect("registered refresh cost")),
            )),
            TimedRefresh { interval, count } => t.timer = Some((interval, count, counter(0))),
            PayCompanions => m.pay_companions = true,
            FinalBossHeal(n) => m.final_healing = m.final_healing.saturating_add(n),
            KillDrop(chance) => t.kill_drop.push(chance),
            EntryGrowth { speed, power, hp } => m.entry_growth.push((counter(0), speed, power, hp)),
            LevelResources { gold, energy } => {
                shop.level_gold = shop.level_gold.saturating_add(gold.into());
                shop.level_energy = shop.level_energy.saturating_add(energy.into());
            }
            StealOnLevel(n) => shop.steal = shop.steal.saturating_add(n),
            RefundRefresh(n) => shop.refund_chance = n,
            LevelRecruit {
                gold,
                offset,
                stars,
            } => {
                shop.level_gold = shop.level_gold.saturating_add(gold.into());
                shop.level_recruits
                    .push(economy::LevelRecruit { offset, stars });
            }
            PromoteOnXp => shop.promote = true,
            PlaneShop { count, cost, gold } => {
                shop.curated = Some(CuratedShop { count, cost, gold });
            }
            PaidRefreshXp(n) => shop.paid_xp = shop.paid_xp.saturating_add(n),
            BeforeDefeat { hp, xp, gold } => t.protections.push(health::Protection {
                source: record.source,
                hp,
                xp,
                gold,
                uses: counter(1),
            }),
            BattleHeal(n) => node.battle_heal = node.battle_heal.saturating_add(n.into()),
            BossHeal(n) => node.boss_heal = node.boss_heal.saturating_add(n.into()),
            MineCrystal(n) => node.mining = n,
        }
    }
    fn modify(&mut self, rule: Modifier) {
        use Modifier::*;
        let Bindings {
            shop,
            node,
            modifiers: m,
            ..
        } = self;
        match rule {
            ShopStars { base, step } => m.shop_stars = Some((base, step)),
            Difficulty { levels, elite_only } => {
                if elite_only {
                    m.elite_reduction = m.elite_reduction.saturating_add(i16::from(levels))
                } else {
                    m.reduction = m.reduction.saturating_add(i16::from(levels))
                }
            }
            SlotBonus { damage, hp } => {
                m.slot_damage = m.slot_damage.saturating_add(damage);
                m.slot_hp = m.slot_hp.saturating_add(hp);
            }
            Population(n) => m.population = m.population.saturating_add(n),
            SharedAha(extra) => shop.shared_aha = Some(extra),
            FleetPrivilege(chance) => m.fleet_privilege = chance,
            Buff(buff) => m.add_buff(buff),
            Team(rule) => m.dynamic.push(rule),
            Member(rule) => m.add_member_rule(rule),
            RandomRowPower { count, front, back } => m.row_power = Some((count, [front, back])),
            DiamondDamage(n) => m.diamond_damage = m.diamond_damage.saturating_add(n),
            RefreshPerInterest(percent) => shop.interest_rolls.push(percent),
            InterestCap(n) => shop.cap = Some(shop.cap.map_or(n, |old| old.max(n))),
            XpDiscount { level, amount } => {
                for value in &mut shop.discount[usize::from(level - 1)..] {
                    *value = value.saturating_add(amount);
                }
            }
            EncounterRewardLevel(n) => {
                node.encounter_upgrade = node.encounter_upgrade.saturating_add(n)
            }
            DisableRightAffix => node.disable_right_affix = true,
            EncounterRewards(n) => node.encounter_rewards = node.encounter_rewards.times(n),
            LossFactor(n) => node.loss_factor = node.loss_factor.max(1).saturating_mul(n),
            StreakMultiplier(n) => node.streak_multiplier = n,
            StreakDifficulty => node.streak_difficulty = true,
        }
    }
    fn replace_rule(&mut self, rule: Replacement, counter: &mut impl FnMut(u32) -> Variable) {
        use Replacement::*;
        let Bindings {
            shop,
            node,
            modifiers: m,
            triggers: t,
        } = self;
        match rule {
            ShopLock { .. } | BenchLimit { .. } => {}
            PromotePurchase { cost, stars } => t.promote.push((cost, stars, counter(1))),
            ExtraSupply => m.extra_supply = true,
            TakeAllSupply { fewer, supplies } => {
                m.supply_reduction = m.supply_reduction.saturating_add(fewer);
                t.all_supply.push(counter(supplies.into()));
            }
            Dissolve(rule) => m.dissolution = Some(rule),
            FuseEquipment => m.fusion = true,
            TemporaryPrivilege(worn) => m.temporary_privilege = Some(worn),
            EquipmentSales => shop.equipment_sales = true,
            SkipBattles(count) => t.skips = Some(counter(count.into())),
            AutoInvestment(quality) => node.auto_investment = Some(quality),
            PromoteEachCost(stars) => t.first_per_cost = Some((stars, counter(0))),
            ExtremeEncounters => node.extreme_encounters = true,
            LuckyCraft => m.lucky_craft = true,
            RecommendedDice => m.recommended_dice = true,
            WelcomePackage { worn, limit } => m.welcome_package = Some((worn, limit)),
            BasicItem(kind) => m.basic_box = Some(kind),
            KeepStreak { extra_loss } => m.keep_streak = Some(extra_loss),
            BattleStars { cost, stars, power } => m.battle_stars.push((cost, stars, power)),
            DisassembleOnSale => m.disassemble = true,
            UpgradeBasic => m.upgrade_basic = true,
            AhaTemplates { damage, choices } => {
                m.aha_damage = damage;
                m.aha_choices = choices;
            }
            DisableInterest => shop.no_interest = true,
            Endorsement { materials, product } => m.endorsement = Some((materials, product)),
            TraitCap(n) => m.trait_cap = Some(m.trait_cap.map_or(n, |cap| cap.min(n))),
            LevelCap(level) => {
                let cap = shop.level_cap.map_or(level, |old| old.min(level));
                shop.level_cap = Some(cap);
            }
            XpPayment(payment) => shop.xp_payment = Some(payment),
            RewardRoute(n) => node.route_threshold = Some(n),
        }
    }
}
