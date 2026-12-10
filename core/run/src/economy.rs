use crate::RunState;

const BASE_BATTLE_GOLD: u32 = 5;

/// 本节点的基础金币和利息。连胜等额外收益另行结算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeGold {
    pub base: u32,
    pub interest: u32,
}

impl NodeGold {
    pub fn battle(coins_at_battle_start: u32) -> Self {
        Self {
            base: BASE_BATTLE_GOLD,
            interest: (coins_at_battle_start / 10).min(5),
        }
    }

    pub fn total(self) -> u32 {
        self.base + self.interest
    }
}

impl RunState {
    /// 战斗正式结算时调用一次。以开战余额算利息，将收益加到当前余额。
    pub fn settle_battle_gold(&mut self, coins_at_battle_start: u32) -> NodeGold {
        let gold = NodeGold::battle(coins_at_battle_start);
        self.coins = self
            .coins
            .checked_add(gold.total())
            .expect("coin balance fits u32");
        gold
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CardPool, Layout};

    #[test]
    fn interest_uses_whole_tens_and_caps_at_five() {
        for (balance, interest) in [
            (0, 0),
            (9, 0),
            (10, 1),
            (19, 1),
            (20, 2),
            (49, 4),
            (50, 5),
            (80, 5),
        ] {
            assert_eq!(NodeGold::battle(balance), NodeGold { base: 5, interest });
        }
    }

    #[test]
    fn refresh_before_battle_can_cost_one_interest() {
        let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 0, 0], 3));
        let mut save = RunState::with_card_pool(
            Layout {
                offers: 1,
                field: 1,
                bench: 1,
                crystal_kinds: 0,
            },
            pool,
        );
        save.set_coins(20);
        let mut refresh = save.clone();
        refresh.buy_shop_refresh(|_| 0).unwrap();
        let opening = refresh.coins();
        assert_eq!(opening, 18);
        assert_eq!(save.settle_battle_gold(20).total(), 7);
        // 独立收益使当前余额又达到 20，利息仍按开战时的 18 算。
        refresh.set_coins(opening + 2);
        assert_eq!(refresh.settle_battle_gold(opening).total(), 6);
        assert_eq!((save.coins(), refresh.coins()), (27, 26));
    }
}
