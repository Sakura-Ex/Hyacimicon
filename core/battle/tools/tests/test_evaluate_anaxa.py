"""核对那刻夏配对实验的独立场景、战斗预算和清场统计。"""
from copy import deepcopy
import unittest

from tools.evaluate_anaxa import attack_vs_speed, load_baseline, summarize, validate_report, variants


class EvaluationTests(unittest.TestCase):
    """用公开场景和合成结果核对开发脚本。"""

    def test_isolated_variants(self) -> None:
        """各变体共享相同预算，并保留实验目标以外的字段。"""
        base = load_baseline(1400)
        cases = variants(base)
        self.assertEqual(base, load_baseline(1400))
        self.assertEqual(load_baseline()["max_av"], 2400)
        for scene in [base, *cases.values()]:
            self.assertEqual(scene["max_av"], 1400)
            self.assertEqual(scene["mechanics"]["cycles"], [1400])
        expected = deepcopy(base)
        expected["allies"][0]["stats"]["attack"] = 660
        self.assertEqual(cases["attack_660"], expected)
        expected = deepcopy(base)
        expected["allies"][0]["stats"]["speed"] = 132
        self.assertEqual(cases["speed_132"], expected)
        expected = deepcopy(base)
        expected["mechanics"]["queue_capacity"] = 1
        self.assertEqual(cases["capacity_1"], expected)
        for name in ("attack_660", "speed_132"):
            crossed = deepcopy(cases[name])
            crossed["mechanics"]["queue_capacity"] = 1
            self.assertEqual(cases[f"capacity_1_{name}"], crossed)

        expected = deepcopy(base)
        hooks = expected["mechanics"]["triggers"]
        hooks[:] = [h for h in hooks if h["event"] != "after_attack"]
        self.assertEqual(cases["no_after_attack_damage"], expected)
        expected = deepcopy(base)
        for hook in expected["mechanics"]["triggers"]:
            for effect in hook["effects"]:
                branch = effect.get("then_effects", [])
                branch[:] = [entry for entry in branch if entry["type"] != "request"]
        self.assertEqual(cases["no_bonus_request"], expected)

    def test_rejects_missing_or_duplicate_extra_skill_requests(self) -> None:
        """普攻和战技必须各登记一次额外战技，避免把失效的对照当成有效实验。"""
        for copies in (0, 2):
            base = load_baseline()
            hook, = (h for h in base["mechanics"]["triggers"]
                     if h["event"] == "before_skill_use" and h["action"] == "140501_basic")
            branch = hook["effects"][0]["then_effects"]
            request = branch.pop()
            self.assertEqual(request["kind"], "extra_skill")
            branch.extend([request] * copies)
            with self.assertRaisesRegex(ValueError, "额外战技请求"):
                variants(base)

    def test_rejects_a_changed_after_attack_effect(self) -> None:
        """收尾监听换成一般伤害时终止附伤对照。"""
        base = load_baseline()
        hook, = (h for h in base["mechanics"]["triggers"] if h["event"] == "after_attack")
        hook["effects"][1]["effects"][0]["effects"][0]["type"] = "elemental_damage"
        with self.assertRaisesRegex(ValueError, "140502_skill 附伤监听结构变化"):
            variants(base)

    def test_invalid_budget(self) -> None:
        """拒绝零和负预算。"""
        for budget in (0, -1):
            with self.assertRaises(ValueError):
                load_baseline(budget)

    def test_clear_pairs(self) -> None:
        """单边未清场时排除该配对，胜场包含恰好 1400 AV 的清场。"""
        result = summarize([1399, 1400, 1401, None, 1300], [1400, 1400, 1400, 1400, None])
        self.assertEqual(result, {
            "wins": 4, "mean_clear_av": 1375, "median_clear_av": 1399.5, "cleared_by_1400": 3,
            "faster": 1, "tied": 1, "slower": 1, "unpaired": 2,
        })
        self.assertIsNone(summarize([None], [None])["median_clear_av"])
        self.assertIsNone(summarize([None], [None])["mean_clear_av"])

    def test_attack_vs_speed(self) -> None:
        """两种容量分别比较攻击相对速度的快慢，浮点微差记为持平。"""
        trials = {
            "attack_660": [1, 2, None],
            "speed_132": [2, 2 + 1e-10, 3],
            "capacity_1_attack_660": [3, 2, 3],
            "capacity_1_speed_132": [2, 1, 3],
        }
        self.assertEqual(attack_vs_speed(trials), {
            "capacity_2": {"faster": 1, "tied": 1, "slower": 0, "unpaired": 1},
            "capacity_1": {"faster": 0, "tied": 1, "slower": 2, "unpaired": 0},
        })

    def test_timeout_and_trace(self) -> None:
        """接受预算耗尽的完整回放，拒绝截断或非法标记。"""
        report = {
            "seed": "42", "outcome": "defeat", "termination": "av_budget_exhausted",
            "elapsed_av": 1400, "trace_truncated": False,
            "events": [{"index": 0, "kind": "cycle_end", "av": 1400, "actor": "$countdown"}],
            "units": [{"id": "anaxa", "ally": True, "alive": True, "hp": 6000}],
        }
        self.assertEqual(validate_report(report, 42), report)
        for flag in (True, 0, None):
            with self.assertRaises(ValueError):
                validate_report({**report, "trace_truncated": flag}, 42)
