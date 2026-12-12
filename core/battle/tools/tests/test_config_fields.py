"""Regression examples for review F1: fields cannot disappear behind known types."""
import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from tools.raw_config.actions import Compiler, Unsupported, PRESENTATION, WAITS, MARKERS
from tools.raw_config.expression import compile_expression


def target(alias: str) -> dict:
    """Create an explicit synthetic target alias."""
    return {'$type': 'RPG.GameCore.TargetAlias', 'Alias': alias}


class FieldConsumptionTests(unittest.TestCase):
    """Exercise the whole supported task family, plus nested container boundaries."""

    def setUp(self) -> None:
        """Use explicit finite bindings without game or private fixture dependencies."""
        self.compiler = Compiler([], {'7': 0.2}, [], 10.0)

    def reject(self, node: dict, pointer: str) -> None:
        """Require rejection to identify the particular unconsumed field."""
        with self.assertRaises(Unsupported) as caught:
            self.compiler.tasks([node], 'probe')
        self.assertIn(pointer, str(caught.exception))
        self.assertEqual(self.compiler.evidence[-1]['handling'], 'rejected')

    def test_original_wait_probe_and_nested_payload_with_valid_time(self) -> None:
        """Both the exact review input and a valid WaitTime with hidden tasks reject."""
        node = {'$type': 'RPG.GameCore.WaitSecond', 'Seconds': {'Value': 0.1},
                'TaskList': [{'$type': 'RPG.GameCore.UnknownNumericTask', 'Value': 10}]}
        self.reject(node, 'probe/0/Seconds')
        node['WaitTime'] = node.pop('Seconds')
        self.reject(node, 'probe/0/TaskList')

    def test_original_delay_target_probe_and_caster_positive(self) -> None:
        """An explicit enemy target cannot silently become a self advance."""
        node = {'$type': 'RPG.GameCore.ModifyCurrentSkillDelayCost',
                'NormalizedValue': {'Value': -0.2}, 'TargetType': target('AbilityTargetEntity')}
        self.reject(node, 'probe/0/TargetType/Alias')
        node['TargetType'] = target('Caster')
        self.assertEqual(self.compiler.tasks([node], 'probe'), [
            {'type': 'advance_next', 'fraction': 0.2, 'target': 'self_unit'}])

    def test_original_predicate_probe_outer_and_inner_fields(self) -> None:
        """Check both wrappers independently rather than masking the inner failure."""
        node = {'$type': 'RPG.GameCore.PredicateTaskList', 'UnknownNumericField': 123,
                'Predicate': {'$type': 'RPG.GameCore.ByIsInsertAction', 'UnknownNumericField': 123},
                'SuccessTaskList': [], 'FailedTaskList': []}
        self.reject(node, 'probe/0/UnknownNumericField')
        del node['UnknownNumericField']
        self.reject(node, 'probe/0/Predicate/UnknownNumericField')

    def test_every_supported_task_rejects_extra_fields(self) -> None:
        """Field closure applies across tasks, not only to the three reported cases."""
        kinds = PRESENTATION | WAITS | MARKERS | {
            'TriggerAbility', 'PredicateTaskList', 'DamageByAttackProperty',
            'ModifyCurrentSkillDelayCost', 'AddModifier'}
        for kind in sorted(kinds):
            with self.subTest(kind=kind):
                self.reject({'$type': 'RPG.GameCore.' + kind, 'Unconsumed': []}, 'probe/0/Unconsumed')

    def test_presentation_nested_shapes_reject_logic(self) -> None:
        """Known display fields are not opaque dictionaries containing task lists."""
        cases = [
            ({'$type': 'RPG.GameCore.VCameraConfigChange', 'CameraConfig': {'NormalConfig': {'TaskList': []}}},
             'CameraConfig/NormalConfig/TaskList'),
            ({'$type': 'RPG.GameCore.TriggerAnimStateWithMove', 'MovingRangeList': [{'TargetType': target('Caster'), 'TaskList': []}]},
             'MovingRangeList/0/TaskList'),
            ({'$type': 'RPG.GameCore.WaitSecond', 'WaitTime': {'Value': 0.1, 'TaskList': []}},
             'WaitTime/TaskList'),
            ({'$type': 'RPG.GameCore.LookAt', 'TargetType': {'TaskList': []}}, 'TargetType'),
        ]
        for node, suffix in cases:
            with self.subTest(suffix=suffix):
                self.reject(node, 'probe/0/' + suffix)

    def test_supported_presentation_fields_remain_valid(self) -> None:
        """Inspected animation, movement and camera values keep their zero-AV role."""
        nodes = [
            {'$type': 'RPG.GameCore.WaitSecond', 'WaitTime': {'IsDynamic': False, 'FixedValue': {'Value': 0.1}}},
            {'$type': 'RPG.GameCore.VCameraConfigChange', 'CameraConfig': {
                'NormalConfig': {'CameraState': 'CameraMotion', 'ResetToDefault': True, 'AnchorOffset': {'X': 1}},
                'BlendConfig': {'BlendType': 'Custom', 'BlendTime': 0.2, 'CustomCurveName': 'example'},
                'OverrideShakeConfigV2': {'ShakeDir': {'X': 0, 'Y': 1, 'Z': 0}, 'ShakeScale': 0.1, 'ShakeTime': 0.2}}},
            {'$type': 'RPG.GameCore.TriggerAnimStateWithMove', 'TargetType': target('Caster'), 'AnimStateName': 'Skill01',
             'MovingRangeList': [{'TargetType': target('AbilityTargetEntity'), 'OffsetTargetDistance': {'Value': 1.3},
                                  'NormalizedTimeStart': {'Value': 0}, 'NormalizedTimeEnd': {'Value': 1}}]},
            {'$type': 'RPG.GameCore.DamagePerformFinish'},
        ]
        self.assertEqual(self.compiler.tasks(nodes, 'probe'), [])
        self.assertTrue(all(row['handling'] in {'presentation_only', 'ordered_marker_zero_av'} for row in self.compiler.evidence))

    def test_full_entry_resolves_its_camera_and_hit_phase(self) -> None:
        """The recursively validated camera adds no effects to the skill's one hit."""
        def reference(name: str) -> dict:
            """Refer to a child ability in the caster context."""
            return {'$type': 'RPG.GameCore.TriggerAbility', 'TargetType': target('Caster'),
                    'AbilityName': {'Value': name}, 'IsSkillPerform': True}

        cue_wait = {'$type': 'RPG.GameCore.WaitAnimState', 'AnimStateName': 'Cue',
                    'TargetType': {'$type': 'RPG.GameCore.TargetFetchCaster'}}
        cue = {'Name': 'cue', 'OnStart': [cue_wait, {
            '$type': 'RPG.GameCore.VCameraConfigChange',
            'CameraConfig': {'NormalConfig': {'CameraState': 'CameraMotion'}},
        }]}
        hit = {'Name': 'hit', 'OnStart': [{
            '$type': 'RPG.GameCore.DamageByAttackProperty',
            'TargetType': target('AbilityTargetEntity'),
            'AttackProperty': {'$type': 'RPG.GameCore.AttackData',
                               'DamageType': {'DamageType': 'Quantum'},
                               'DamagePercentage': {'Value': 0.4}},
        }]}
        entry = {'Name': 'entry', 'OnStart': [
            {'$type': 'RPG.GameCore.LookAt', 'TargetType': 'AbilityTargetEntity', 'Duration': 0.25},
            reference('cue'), reference('hit'),
            {'$type': 'RPG.GameCore.TriggerEffect', 'TargetType': target('SkillPointEntity'),
             'EffectPath': 'Effects/Synthetic.prefab', 'ForceSimulateImmediately': False},
        ]}
        self.compiler.abilities.update(
            {item['Name']: (item, item['Name'] + '#/AbilityList/0') for item in [entry, cue, hit]})
        expected = self.compiler.ability('hit')
        self.assertEqual(expected[0]['ratio'], 0.4)
        self.compiler.evidence.clear()
        self.assertEqual(self.compiler.ability('entry'), expected)
        self.assertEqual(
            [row['handling'] for row in self.compiler.evidence
             if row['pointer'].startswith('cue#/AbilityList/0/OnStart/')],
            ['ordered_marker_zero_av', 'presentation_only'],
        )

        cue_wait['TargetType']['TaskList'] = []
        with self.assertRaisesRegex(Unsupported, r'cue#/AbilityList/0/OnStart/0/TargetType/TaskList'):
            self.compiler.ability('entry')

        del self.compiler.abilities['cue']
        with self.assertRaisesRegex(Unsupported, 'missing ability cue'):
            self.compiler.ability('entry')

    def test_trigger_effect_requires_the_inspected_visual_shape(self) -> None:
        """Reject immediate simulation, missing flags, and a different target alias."""
        effect = {'$type': 'RPG.GameCore.TriggerEffect', 'TargetType': target('SkillPointEntity'),
                  'EffectPath': 'Effects/Synthetic.prefab', 'ForceSimulateImmediately': False}
        self.reject(dict(effect, ForceSimulateImmediately=True), 'probe/0/ForceSimulateImmediately')
        self.reject(dict(effect, ForceSimulateImmediately=0), 'probe/0/ForceSimulateImmediately')
        self.reject(dict(effect, TargetType=target('Caster')), 'probe/0/TargetType/Alias')
        del effect['ForceSimulateImmediately']
        self.reject(effect, 'probe/0/ForceSimulateImmediately')

    def test_look_at_duration_rejects_invalid_scalars(self) -> None:
        """Reject negative durations, invalid scalar types, and object payloads."""
        for value in (-1, 10**309, True, float('inf'), {'Value': 1}):
            with self.subTest(value=value):
                self.reject({'$type': 'RPG.GameCore.LookAt', 'Duration': value}, 'probe/0/Duration')

    def test_duplicate_json_fields_reject_before_compilation(self) -> None:
        """Neither a request nor a raw task can overwrite an earlier field."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            ability = root / 'ability.json'
            request = root / 'request.json'
            output = root / 'output.json'
            ability.write_text(
                '{"AbilityList":[{"Name":"probe","OnStart":[{'
                '"$type":"RPG.GameCore.TriggerEffect","ForceSimulateImmediately":true,'
                '"ForceSimulateImmediately":false}]}]}',
                encoding='utf-8',
            )
            request.write_text(json.dumps({
                'ability_files': [str(ability)], 'bindings': {}, 'active_points': [],
                'hit_energy': 0.0, 'entry': 'probe',
            }), encoding='utf-8')
            command = [sys.executable, '-B', '-m', 'tools.raw_config', str(request), str(output)]
            cwd = Path(__file__).resolve().parents[2]
            response = subprocess.run(command, cwd=cwd, capture_output=True, text=True)
            self.assertEqual(response.returncode, 2, response.stderr)
            self.assertIn("duplicate JSON field 'ForceSimulateImmediately'", response.stderr)
            self.assertFalse(output.exists())
            request.write_text('{"hit_energy":0,"hit_energy":null}', encoding='utf-8')
            response = subprocess.run(command, cwd=cwd, capture_output=True, text=True)
            self.assertEqual(response.returncode, 2, response.stderr)
            self.assertIn("duplicate JSON field 'hit_energy'", response.stderr)
            self.assertFalse(output.exists())

    def test_numeric_literals_are_checked_before_float_conversion(self) -> None:
        """Keep a nonzero input from becoming zero during JSON decoding."""
        from tools.raw_config.schema import read_json

        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / 'source.json'
            for literal in ('1e-400', '-1e-400', '1e400'):
                with self.subTest(literal=literal):
                    source.write_text('{"value":' + literal + '}', encoding='utf-8')
                    with self.assertRaisesRegex(ValueError, r'#/value: number outside supported'):
                        read_json(source)
            source.write_text('{"value":0e-400}', encoding='utf-8')
            self.assertEqual(read_json(source), {'value': 0.0})

    def test_animation_wait_reports_invalid_target_type(self) -> None:
        """Counting typed nodes leaves malformed values to positioned validation."""
        node = {
            '$type': 'RPG.GameCore.WaitAnimState',
            'TargetType': {'$type': []},
            'AnimStateName': 'Skill01',
        }
        self.compiler.scan(node)
        self.reject(node, 'probe/0/TargetType/$type')

    def test_negating_non_numeric_binding_cannot_convert_it_to_zero(self) -> None:
        """Reject a boolean binding before a numeric opcode can coerce it."""
        compiler = Compiler([], {'123': False}, [], None)
        value = {
            'IsDynamic': True,
            'PostfixExpr': {'OpCodes': 'AQAOEQ==', 'FixedValues': [], 'DynamicHashes': [123]},
        }
        with self.assertRaisesRegex(Unsupported, r'probe/SPHitRatio: expected finite numeric scalar'):
            compiler.number(value, 'probe/SPHitRatio')

    def test_numeric_wrappers_and_unused_operands_are_closed(self) -> None:
        """Legacy scalar and shared runtime expression compilers reject the same payloads."""
        cases = [
            ({'Value': 2, 'TaskList': []}, '/TaskList'),
            ({'IsDynamic': False, 'FixedValue': {'Value': 2, 'Other': 0}}, '/FixedValue/Other'),
            ({'IsDynamic': True, 'PostfixExpr': {'OpCodes': 'AQAR', 'FixedValues': [], 'DynamicHashes': [7], 'Other': 0}}, '/PostfixExpr/Other'),
            ({'IsDynamic': True, 'PostfixExpr': {'OpCodes': 'AQAR', 'FixedValues': [{'Value': 1, 'Other': 0}], 'DynamicHashes': [7]}}, '/PostfixExpr/FixedValues/0/Other'),
        ]
        for node, suffix in cases:
            with self.subTest(suffix=suffix):
                with self.assertRaises(Unsupported) as old:
                    self.compiler.number(node, 'value')
                self.assertIn('value' + suffix, str(old.exception))
                with self.assertRaises(ValueError) as runtime:
                    compile_expression(node, {'7': 0.2}, 'value')
                self.assertIn('value' + suffix, str(runtime.exception))

    def test_reference_target_and_name_wrapper_are_consumed(self) -> None:
        """References retain explicit caster context and cannot hide nested logic."""
        self.compiler.abilities['child'] = ({'Name': 'child', 'OnStart': []}, 'source#/AbilityList/0')
        node = {'$type': 'RPG.GameCore.TriggerAbility', 'TargetType': target('Caster'),
                'AbilityName': {'Value': 'child'}, 'IsSkillPerform': True}
        self.assertEqual(self.compiler.tasks([node], 'probe'), [])
        bad = copy.deepcopy(node); bad['AbilityName']['Unknown'] = 1
        self.reject(bad, 'probe/0/AbilityName/Unknown')
        bad = copy.deepcopy(node); bad['TargetType'] = target('AbilityTargetEntity')
        self.reject(bad, 'probe/0/TargetType/Alias')
        bad = copy.deepcopy(node); bad['IsSkillPerform'] = False
        self.reject(bad, 'probe/0/IsSkillPerform')

    def test_modifier_payload_and_callbacks_are_checked(self) -> None:
        """Pure preview bookkeeping passes; hidden state callbacks/values do not."""
        definition = {'ModifierAffectedPreshowConfig': {
            'SkillTypes': ['Normal'], 'TargetType': target('ModifierOwnerEntity'),
            'ActionDelayPreshowConfig': {'AddDelayRatio': {'Value': -0.2}}},
            '_CallbackList': [{'Event': 'OnActionEnd', 'CallbackConfig': [{'$type': 'RPG.GameCore.RemoveSelfModifier'}]}],
            'Stacking': 'Multiple'}
        task = {'$type': 'RPG.GameCore.AddModifier', 'TargetType': target('Caster'), 'ModifierName': {'Value': 'preview'}}
        cases = [('valid', None), ('callback_extra', '/_CallbackList/0/CallbackConfig/0/Unknown'),
                 ('preview_nested', '/ModifierAffectedPreshowConfig/TaskList'), ('dynamic_extra', '/OnStart/0/DynamicValues/Unknown')]
        for case, expected in cases:
            with self.subTest(case=case), tempfile.TemporaryDirectory() as folder:
                modifier = copy.deepcopy(definition); node = copy.deepcopy(task)
                if case == 'callback_extra': modifier['_CallbackList'][0]['CallbackConfig'][0]['Unknown'] = 1
                if case == 'preview_nested': modifier['ModifierAffectedPreshowConfig']['TaskList'] = []
                if case == 'dynamic_extra': node['DynamicValues'] = {'Unknown': {'Value': 3}}
                path = Path(folder) / 'source.json'
                path.write_text(json.dumps({'AbilityList': [{'Name': 'entry', 'Modifiers': {'preview': modifier}, 'OnStart': [node]}]}))
                compiler = Compiler([path], {}, [], 0)
                if expected is None:
                    self.assertEqual(compiler.ability('entry'), [])
                else:
                    with self.assertRaises(Unsupported) as caught: compiler.ability('entry')
                    self.assertIn(expected, str(caught.exception))

    def test_unselected_branch_is_reported_and_malformed_list_rejects(self) -> None:
        """Known regular context excludes insert-only logic without claiming coverage."""
        node = {'$type': 'RPG.GameCore.PredicateTaskList', 'Predicate': {'$type': 'RPG.GameCore.ByIsInsertAction'},
                'SuccessTaskList': [{'$type': 'RPG.GameCore.UnknownInsertOnlyTask'}],
                'FailedTaskList': [{'$type': 'RPG.GameCore.ModifyCurrentSkillDelayCost', 'NormalizedValue': {'Value': -0.2}}]}
        self.assertEqual(self.compiler.tasks([node], 'probe')[0]['fraction'], 0.2)
        excluded = [e for e in self.compiler.evidence if e['handling'] == 'not_selected_declared_regular_context']
        self.assertEqual(excluded[0]['pointer'], 'probe/0/SuccessTaskList')
        self.assertEqual(excluded[0]['task_count'], 1)
        node['SuccessTaskList'] = {'TaskList': []}
        self.reject(node, 'probe/0/SuccessTaskList')


if __name__ == '__main__':
    unittest.main()
