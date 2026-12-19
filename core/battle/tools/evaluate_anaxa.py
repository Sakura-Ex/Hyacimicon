"""用开发版 hcwa-battle 对那刻夏 S2 样例做配对实验。

从仓库根目录运行 python core/battle/tools/evaluate_anaxa.py。
每组使用相同种子，另核对种子 42 的两份完整报告。
"""
from __future__ import annotations

import argparse
from copy import deepcopy
import json
import math
import os
from pathlib import Path
from statistics import fmean, median
import subprocess
from tempfile import TemporaryDirectory

BATTLE = Path(__file__).resolve().parents[1]
SCENARIO = BATTLE / "examples/anaxa-s2-full-battle.json"
CLI = BATTLE.parents[1] / "target/debug" / ("hcwa-battle.exe" if os.name == "nt" else "hcwa-battle")
BONUS = "anaxa_bonus_skill_approx"


def load_baseline(budget: int | None = None) -> dict:
    """读取那刻夏样例，可指定单轮战斗预算。

    Args:
        budget: 正整数 AV。省略时沿用样例中的预算。

    Raises:
        ValueError: 指定预算非法或样例已改为多轮。
    """
    base = json.loads(SCENARIO.read_text(encoding="utf-8"))
    if budget is not None:
        if type(budget) is not int or budget <= 0:
            raise ValueError("--budget 必须为正整数")
        if base["mechanics"]["cycles"] != [base["max_av"]]:
            raise ValueError("预算覆盖要求样例只有一轮且与 max_av 相同")
        base["max_av"] = budget
        base["mechanics"]["cycles"] = [budget]
    return base


def variants(base: dict) -> dict[str, dict]:
    """复制基线，生成单变量和交叉实验，遇到场景结构变化时停止。

    Args:
        base: 已设定本次实验预算的那刻夏样例。

    Returns:
        以实验名称为键的七份独立场景。
    """
    hero, = base["allies"]
    stats = hero["stats"]
    if (hero["id"], stats["attack"], stats["speed"], base["mechanics"]["queue_capacity"]) != (
        "anaxa", 600, 120, 2
    ):
        raise ValueError("需要那刻夏攻击 600、速度 120、队列容量 2 的基线")

    attack, speed, capacity, pursuit, bonus = (deepcopy(base) for _ in range(5))
    attack["allies"][0]["stats"]["attack"] = 660
    speed["allies"][0]["stats"]["speed"] = 132
    attack_one, speed_one = deepcopy(attack), deepcopy(speed)
    for scene in (capacity, attack_one, speed_one):
        scene["mechanics"]["queue_capacity"] = 1

    hooks = pursuit["mechanics"]["triggers"]
    for action in ("140502_skill", BONUS):
        hook, = (h for h in hooks if h["owner"] == "anaxa"
                 and h["event"] == "after_attack" and h["action"] == action)
        counter, repeat = hook["effects"]
        retarget, = repeat["effects"]
        hit, = retarget["effects"]
        if (counter["key"], repeat["type"], retarget["type"], hit["type"]) != (
            "Purse_Attack_Count", "repeat", "retarget_attack_random", "additional_damage"
        ):
            raise ValueError(f"{action} 附伤监听结构变化")
        hooks.remove(hook)

    request = {"type": "request", "kind": "follow_up", "action": BONUS, "target": "self_unit"}
    removed = []
    for hook in bonus["mechanics"]["triggers"]:
        if hook["owner"] == "anaxa" and hook["event"] == "before_skill_use":
            for effect in hook["effects"]:
                if effect["type"] == "conditional" and request in effect["then_effects"]:
                    if effect["then_effects"].count(request) != 1:
                        raise ValueError("同一分支有重复的额外战技请求")
                    effect["then_effects"].remove(request)
                    removed.append(hook["action"])
    if sorted(removed) != ["140501_basic", "140502_skill"]:
        raise ValueError("需要普攻和战技各一条额外战技请求")
    return {
        "attack_660": attack,
        "speed_132": speed,
        "capacity_1": capacity,
        "capacity_1_attack_660": attack_one,
        "capacity_1_speed_132": speed_one,
        "no_after_attack_damage": pursuit,
        "no_bonus_request": bonus,
    }


def simulate(cli: Path, scene: Path, seed: int) -> dict:
    """运行单局并校验种子、终止条件、AV 和回放字段。

    Returns:
        包含完整事件和单位结果的模拟报告。

    Raises:
        ValueError: 命令失败、战斗未完成或事件记录被截断。
    """
    run = subprocess.run(
        [cli, "simulate", scene, str(seed)], capture_output=True, encoding="utf-8", timeout=60
    )
    if run.returncode:
        raise ValueError(f"simulate 退出码 {run.returncode}，{run.stderr.strip()}")
    return validate_report(json.loads(run.stdout), seed)


def validate_report(report: dict, seed: int) -> dict:
    """核对种子、终止条件、AV 和回放字段，校验通过后返回原报告。"""
    if report["seed"] != str(seed) or (report["outcome"], report["termination"]) not in {
        ("victory", "enemies_defeated"), ("defeat", "allies_defeated"),
        ("defeat", "av_budget_exhausted"), ("draw", "both_defeated"),
    }:
        raise ValueError("报告种子不符或战斗未正常结束")
    if report["trace_truncated"] is not False:
        raise ValueError("回放截断标记应为 false")
    av = report["elapsed_av"]
    if type(av) not in (int, float) or not math.isfinite(av) or av < 0:
        raise ValueError(f"无效 elapsed_av {av!r}")
    for key in ("events", "units"):
        rows = report[key]
        if not isinstance(rows, list) or not rows or not all(isinstance(row, dict) for row in rows):
            raise ValueError(f"缺少有效的 {key} 记录")
    return report


def evaluate(cli: Path, scene: Path, count: int) -> list[float | None]:
    """按种子顺序返回清场 AV，未清场记为 None，重跑 42 时对比完整报告。

    Args:
        cli: 已启用 diagnostics 的模拟器路径。
        scene: 单组场景文件。
        count: 统计从 0 开始的连续种子数，额外重跑不计入场数。
    """
    times: list[float | None] = []
    seeds = range(count) if count > 42 else [*range(count), 42]
    for seed in seeds:
        try:
            report = simulate(cli, scene, seed)
            if seed == 42 and report != simulate(cli, scene, seed):
                raise ValueError("重跑报告不一致")
        except (ValueError, KeyError, TypeError, OSError, subprocess.TimeoutExpired) as exc:
            raise ValueError(f"{scene.name} seed={seed}，{exc}") from exc
        if seed < count:
            times.append(report["elapsed_av"] if report["outcome"] == "victory" else None)
    return times


def compare(times: list[float | None], baseline: list[float | None]) -> dict[str, int]:
    """按相同种子比较前组相对后组的清场速度，任一组未清场记为未配对。"""
    differences = [a - b for a, b in zip(times, baseline, strict=True)
                   if a is not None and b is not None]
    # 忽略同一行动时刻因浮点累加产生的微小差异。
    return {
        "faster": sum(d < -1e-9 for d in differences),
        "tied": sum(abs(d) <= 1e-9 for d in differences),
        "slower": sum(d > 1e-9 for d in differences),
        "unpaired": len(times) - len(differences),
    }


def summarize(times: list[float | None], baseline: list[float | None]) -> dict:
    """统计胜场和清场 AV，仅在同种子两组都清场时比较快慢。

    Args:
        times: 实验组各场清场 AV，未清场记为 None。
        baseline: 相同种子顺序的基线清场 AV。
    """
    wins = [av for av in times if av is not None]
    return {
        "wins": len(wins),
        "mean_clear_av": fmean(wins) if wins else None,
        "median_clear_av": median(wins) if wins else None,
        "cleared_by_1400": sum(av <= 1400 for av in wins),
        **compare(times, baseline),
    }


def attack_vs_speed(results: dict[str, list[float | None]]) -> dict[str, dict[str, int]]:
    """按容量分别统计同种子下攻击组相对速度组的清场快慢。"""
    return {
        "capacity_2": compare(results["attack_660"], results["speed_132"]),
        "capacity_1": compare(results["capacity_1_attack_660"], results["capacity_1_speed_132"]),
    }


def main() -> None:
    """读取基线，在临时目录运行各变体，全部通过后输出 JSON。"""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=CLI)
    parser.add_argument("--count", type=int, default=64, help="从种子 0 开始的场数")
    parser.add_argument("--budget", type=int, help="覆盖所有组的单轮 AV 预算，须为正整数")
    args = parser.parse_args()
    if not 1 <= args.count <= 2**64:
        parser.error("场数须为正数且种子须在 u64 范围内")
    try:
        base = load_baseline(args.budget)
        cases = variants(base)
        with TemporaryDirectory() as directory:
            source = SCENARIO
            if args.budget is not None:
                source = Path(directory) / "baseline.json"
                source.write_text(json.dumps(base, allow_nan=False), encoding="utf-8")
            baseline = evaluate(args.cli, source, args.count)
            results = {"baseline": baseline}
            for name, case in cases.items():
                scene = Path(directory) / f"{name}.json"
                scene.write_text(json.dumps(case, allow_nan=False), encoding="utf-8")
                results[name] = evaluate(args.cli, scene, args.count)
    except (OSError, ValueError, KeyError, TypeError, IndexError) as exc:
        parser.error(str(exc))
    groups = {name: summarize(times, baseline) for name, times in results.items()}
    for group in groups.values():
        group["seed_42_report_identical"] = True
    print(json.dumps({
        "count": args.count,
        "budget": base["max_av"],
        "groups": groups,
        "attack_vs_speed": attack_vs_speed(results),
    }, indent=2))


if __name__ == "__main__":
    main()
