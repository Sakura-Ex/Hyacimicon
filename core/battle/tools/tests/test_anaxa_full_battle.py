"""Check the public builder contract and its checked-in, deterministic artifact."""
import json
import unittest
from pathlib import Path

from tools.scenarios.anaxa import build


class PublicScenarioTests(unittest.TestCase):
    """Keep the runnable fixture reproducible without local/private dependencies."""

    def test_checked_in_scene_matches_builder(self) -> None:
        """Reconstruction must match the complete checked-in scene exactly."""
        scene = Path(__file__).resolve().parents[2] / "examples" / "anaxa-s2-full-battle.json"
        self.assertEqual(json.loads(scene.read_text(encoding="utf-8")), build())

    def test_disclosure_queues_the_same_five_hit_skill_on_basic_or_skill_entry(self) -> None:
        """Both requests reuse the regular skill and evaluate disclosure before the first hit."""
        scene = build()
        ultimate, skill, basic = scene["allies"][0]["actions"]
        self.assertEqual([a["kind"] for a in (ultimate, skill, basic)], ["ultimate", "skill", "basic"])
        self.assertEqual((skill["id"], skill["sp_cost"], skill["energy_gain"]), ("140502_skill", 1, 30))
        bounce, = skill["effects"]
        self.assertEqual(scene["provenance"]["data_snapshot"], "anaxa_s2_explicit_queue_v3")
        self.assertEqual((bounce["type"], bounce["selection"], bounce["repeat_factor"]),
                         ("dynamic_bounce", "prefer_unhit", 1))
        self.assertEqual(bounce["hits"], {"op": "constant", "value": 5})
        hit, = bounce["effects"]
        self.assertEqual((hit["type"], hit["target"]), ("elemental_damage", "context_target"))
        self.assertEqual(hit["ratio"], {"op": "constant", "value": 0.7})
        self.assertEqual(hit["element"], {"selection": "fixed", "element": "wind"})
        self.assertEqual(hit["attack_type"], "direct")

        requests = []
        for hook in scene["mechanics"]["triggers"]:
            for effect in hook["effects"]:
                if effect["type"] != "conditional":
                    continue
                branch = effect["then_effects"]
                if any(entry["type"] == "request" for entry in branch):
                    self.assertEqual((hook["event"], hook["subject"]), ("before_skill_use", "anaxa"))
                    self.assertEqual(effect["condition"], {
                        "type": "has_modifier", "id": "sublimation_disclosure", "target": "ability_target",
                    })
                    bonus, request = branch
                    self.assertEqual(bonus["id"], "disclosure_damage")
                    self.assertEqual(request, {
                        "type": "request", "kind": "extra_skill", "action": "140502_skill", "target": "self_unit",
                    })
                    requests.append(hook["action"])
        self.assertCountEqual(requests, ["140501_basic", "140502_skill"])

    def test_pursuits_resolve_as_additional_damage_after_automatic_finish(self) -> None:
        """Regular and extra casts use a single counter and a single after-attack listener."""
        scene = build()
        self.assertNotIn('"attack_finish"', json.dumps(scene["allies"]))
        hooks = scene["mechanics"]["triggers"]
        increments = [
            hook["action"] for hook in hooks if hook["event"] == "before_skill_use"
            for effect in hook["effects"]
            if effect["type"] == "set_dynamic_value" and effect["key"] == "Skill_Count"
        ]
        self.assertEqual(increments, ["140502_skill"])
        after, = (hook for hook in hooks if hook["event"] == "after_attack")
        self.assertEqual(after["action"], "140502_skill")
        pursuit = after["effects"][1]["effects"][0]["effects"][0]
        self.assertEqual(pursuit["type"], "additional_damage")
        self.assertEqual(pursuit["attack_type"], "pursued")
        self.assertFalse(pursuit.get("counts_as_hit", False))

    def test_initial_state_has_no_precharged_passive_or_energy(self) -> None:
        """Required triggers must arise during runtime, never from primed resources."""
        scene = build()
        self.assertEqual(scene["allies"][0]["initial_energy"], 0)
        self.assertEqual(scene["mechanics"]["dynamic_values"]["anaxa"]["GridFight_S2_Current_MagicLayer"], 0)
        self.assertEqual(len(scene["waves"][0]), 6)
        self.assertEqual(scene["mechanics"]["queue_capacity"], 2)
        self.assertTrue(any("omitted:" in line for line in scene["mechanics"]["assumptions"]))


if __name__ == "__main__":
    unittest.main()
