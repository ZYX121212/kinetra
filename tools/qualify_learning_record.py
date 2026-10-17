#!/usr/bin/env python3
"""Read-only association of explicitly selected learning model and Episode sources.

No API, worker launch, actuation, authentication or cross-task learning. The public
Rust model-history and Episode replayers remain authoritative for typed replay.
JSON/Protobuf inspection independently joins their original identities and poses.
Only the explicitly supplied new output directory is written. Python -O is refused.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import stat
import struct
import subprocess


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def read(path):
    descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    with os.fdopen(descriptor, 'rb') as source:
        info = os.fstat(source.fileno())
        need(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, 'regular single-link source required')
        need(info.st_size <= 1_048_576, 'source exceeds read bound')
        data = source.read(1_048_577)
        need(len(data) <= 1_048_576, 'source exceeds read bound')
        return data


def obj(path):
    def pairs(items):
        result = {}
        for key, value in items:
            need(key not in result, 'duplicate JSON field')
            result[key] = value
        return result
    return json.loads(read(path), object_pairs_hook=pairs)


def inventory(directory):
    files = list(directory.iterdir())
    need(0 < len(files) <= 256, 'directory source count out of bounds')
    return {p.name: hashlib.sha256(read(p)).hexdigest() for p in files}


def pb(raw):
    fields = {}
    index = 0
    def varint():
        nonlocal index
        value = 0
        for shift in range(0, 70, 7):
            need(index < len(raw), 'truncated wire value')
            byte = raw[index]
            index += 1
            value |= (byte & 127) << shift
            if byte < 128:
                return value
        raise ValueError('wire integer overflow')
    while index < len(raw):
        tag = varint()
        field, wire = tag >> 3, tag & 7
        need(field > 0, 'invalid field')
        if wire == 0:
            value = varint()
        else:
            need(wire in (1, 2, 5), 'unsupported wire')
            length = varint() if wire == 2 else (8 if wire == 1 else 4)
            need(length <= len(raw) - index, 'truncated wire payload')
            value = raw[index:index + length]
            index += length
        fields.setdefault(field, []).append(value)
    return fields


def one(fields, key, default=None):
    if key not in fields:
        need(default is not None, 'missing wire field')
        return default
    need(len(fields[key]) == 1, 'duplicate singular wire field')
    return fields[key][0]


def sealed(raw):
    envelope = pb(raw)
    body = one(envelope, 1)
    need(hashlib.sha256(body).digest() == one(envelope, 2), 'Episode digest differs')
    return pb(body)


def floating(fields, key):
    value = struct.unpack('<d', one(fields, key, b'\0' * 8))[0]
    need(math.isfinite(value), 'nonfinite physical value')
    return value


def run(args, output, label):
    env = dict(os.environ)
    env.pop('OPENAI_API_KEY', None)
    env.pop('DEEPSEEK_API_KEY', None)
    result = subprocess.run([str(x) for x in args], capture_output=True, env=env, timeout=30)
    log = result.stdout + result.stderr
    (output / (label + '.log')).write_bytes(log)
    need(result.returncode == 0, 'typed replay refused: ' + label)
    return log.decode('utf-8')


def equal_feedback(original, normalized, path='', differences=None):
    """Only known JSON floating projection fields permit one ULP, never physical bytes."""
    if original == normalized:
        return
    if isinstance(original, dict) and isinstance(normalized, dict):
        need(original.keys() == normalized.keys(), 'feedback fields differ')
        for key in original:
            equal_feedback(original[key], normalized[key], path + '.' + key, differences)
        return
    need(path in ('.x_meters', '.y_meters', '.heading_radians') and
         isinstance(original, float) and isinstance(normalized, float), 'feedback differs: ' + path)
    difference = abs(original - normalized)
    bound = max(math.ulp(original), math.ulp(normalized))
    need(math.isfinite(original) and math.isfinite(normalized) and difference <= bound,
         'feedback numeric projection exceeds one ULP')
    differences.append({'path': path, 'original': original, 'normalized': normalized,
                        'difference': difference, 'maximum_one_ulp': bound})


def verify(args):
    model = args.model_directory
    physical = args.physical_directory
    before_model, before_physical = inventory(model), inventory(physical)
    origin = obj(args.task_origin)
    need(origin == obj(physical / 'original-task.json'), 'independent original task differs')
    root, close = obj(args.model_root), obj(args.model_close)
    scope = (origin['task_id'], origin['session_id'], args.clock)
    need((root['task'], root['session'], root['clock']) == scope, 'model and original task differ')
    context = root['payload']['original_context']
    bootstrap = json.loads(context.split('\nUser: ', 1)[0].removeprefix('Original immutable task: '))
    need(bootstrap['task_id'] == scope[0] and bootstrap['session_id'] == scope[1] and
         bootstrap['session'] == 'learning_simulation_v1', 'bootstrap differs')
    need(origin['x_meters'] == origin['y_meters'] == origin['heading_radians'] == 0,
         'this reviewed verifier supports the original home-zero planar body only')
    model_log = run([args.supervisor, '--learning-model-replay', *scope, args.model_root,
                     args.model_close, model], args.output, 'model-history')
    need('new_execution=unavailable' in model_log, 'unexpected replay mode')
    attempts = close['payload']['attempts']
    need(0 < attempts <= 24, 'invalid original attempt count')
    reference = obj(physical / 'reference.json')
    need(hashlib.sha256(reference['content'].encode()).hexdigest() == reference['digest'],
         'reference digest differs')
    reference_seen = False
    candidate_calls, failed_results, passed_results, statuses = [], [], [], []
    pending = []
    reported_tokens = {'input': 0, 'output': 0}
    for index in range(attempts):
        prefix = f'attempt-{index:02}-'
        request = obj(model / (prefix + 'request.json'))
        response = obj(model / (prefix + 'response.json'))
        decision = obj(model / (prefix + 'decision.json'))
        need(response['payload']['model'] == {'name': root['payload']['model'], 'provider': 'deepseek'},
             'actual normalized provider/model differs')
        need(response['payload']['provider_events'], 'provider provenance events absent')
        for name in reported_tokens:
            reported_tokens[name] += response['payload']['usage'].get(name + '_tokens', 0)
        calls = [c for c in response['payload']['content'] if c.get('type') == 'tool_call']
        result_path = model / (prefix + 'tool-result.json')
        if not result_path.exists():
            need(index == attempts - 1 and close['payload']['end'] == 'CallerFailed',
                 'nonterminal tool result missing')
            pending.append({'attempt': index, 'normalized_decision_accepted': decision['payload']['accepted'],
                            'outcome': 'unavailable', 'execution': 'not_inferred',
                            'proposed_tools': [c['name'] for c in calls]})
            continue
        need(len(calls) == 1, 'one original tool proposal required')
        call = calls[0]
        result = json.loads(obj(result_path)['payload']['original_result'])
        need(obj(result_path)['payload']['call_id'] == call['id'], 'feedback call differs')
        if 'status' in result:
            statuses.append(result['status'])
        if result.get('reference_retained'):
            need(result['reference'] == reference and result['reference_id'] == reference['digest'],
                 'model reference differs from original retained bytes')
            reference_seen = True
        if call['name'] == 'submit_dance_candidate' and result.get('candidate_accepted'):
            revision = result['candidate_revision']
            need(reference_seen and call['arguments'] == obj(physical / f'candidate-{revision}.json'),
                 'model candidate differs from accepted original')
            candidate_calls.append(revision)
        if 'failed_evidence' in result:
            failed_results.append(result)
        if result.get('trial_passed') or result.get('formal_verified'):
            passed_results.append(result)
    need(reference_seen and candidate_calls and statuses, 'original learning associations missing')
    for previous, current in zip(statuses, statuses[1:]):
        for field in ('model_calls', 'candidates', 'trials', 'motions', 'simulation_time_nanos'):
            need(current[field] >= previous[field], 'original counter/time regressed')
    episodes, differences, ids, trial_devices = [], [], set(), set()
    budgets = []
    for result in failed_results + passed_results:
        failed = 'failed_evidence' in result
        summary = result['failed_evidence'] if failed else result
        revision = summary['candidate_revision']
        formal = summary.get('formal_verified', False)
        stage = 'formal' if formal else 'trial'
        stored = obj(physical / f'{stage}-{revision}-{"failure" if failed else "result"}.json')
        if failed:
            equal_feedback(stored, summary, differences=differences)
            need(not summary['task_completed'] and summary['stationary'] and
                 summary['task_id'] == scope[0] and summary['session_id'] == scope[1] and
                 summary['clock_id'] == origin['clock_id'] and
                 summary['original_task_deadline_nanos'] == origin['deadline_nanos'], 'failed scope differs')
            limits, used = summary['budget_limits'], summary['budget_used']
            need(limits == [32, 2, 24, 48, 3, 4, 3] and len(used) == len(limits) and
                 all(0 <= value <= maximum for value, maximum in zip(used, limits)), 'original budget differs')
            need(used[0] == result['status']['motions'] and used[2] == result['status']['model_calls'] and
                 used[5] == result['status']['candidates'] and used[6] == result['status']['trials'],
                 'feedback budget counters differ')
            budgets.append({'limits': limits, 'used': used})
            paths = [(e['file'], e['phase'], e['execution_id'], e['episode_id']) for e in summary['episodes']]
            need(len(paths) == summary['durable_failed_episodes_replayed'] and
                 paths[-1][1] == 'Terminal', 'failed original episodes missing terminal')
            need(result['status']['simulation_time_nanos'] >= summary['observed_at_nanos'],
                 'parent time precedes actual failure stop')
        else:
            for key in stored:
                need(key in result and stored[key] == result[key], 'success feedback differs: ' + key)
            paths = [(f'{stage}-{revision}-cue-{i}.pb', 'Completed', x, e)
                     for i, (x, e) in enumerate(zip(summary['execution_ids'], summary['episode_ids']))]
            need(len(paths) == summary['durable_episodes_replayed'], 'complete episodes missing')
        need(revision in candidate_calls, 'physical candidate not originally accepted from model')
        candidate = obj(physical / f'candidate-{revision}.json')
        need(candidate['reference_id'] == reference['digest'], 'physical reference differs')
        need((formal and summary['device_id'] == origin['device_id']) or
             (not formal and summary['device_id'] != origin['device_id']), 'trial/formal device differs')
        if not formal:
            need(summary['device_id'] not in trial_devices, 'trial device reused')
            trial_devices.add(summary['device_id'])
        for cue_index, (filename, phase, execution, episode) in enumerate(paths):
            need(Path(filename).name == filename and execution not in ids and episode not in ids,
                 'unsafe filename or duplicate physical identity')
            ids.update((execution, episode))
            raw = read(physical / filename)
            frame = sealed(raw)
            events = [pb(e) for e in frame[6]]
            proposals = [pb(one(e, 12)) for e in events if 12 in e]
            need(len(proposals) == 1, 'one original physical proposal required')
            proposed = proposals[0]
            need(int.from_bytes(one(proposed, 7), 'big') == int(origin['principal_id'], 16) and
                 int.from_bytes(one(proposed, 8), 'big') == int(scope[1], 16) and
                 one(proposed, 6) == revision, 'physical authority/candidate scope differs')
            pose = pb(one(pb(one(proposed, 12)), 2))
            cue = candidate['cues'][cue_index]
            need(int.from_bytes(one(pose, 1), 'big') == int(origin['map_frame'], 16), 'target frame differs')
            expected = (cue['x_mm'] / 1000, cue['y_mm'] / 1000,
                        (cue['heading_milliradians'] / 1000 + math.pi) % math.tau - math.pi)
            need(tuple(floating(pose, i) for i in (2, 3, 4)) == expected, 'physical target differs from model candidate')
            for event in events:
                need(int.from_bytes(one(event, 3), 'big') == int(episode, 16) and
                     int.from_bytes(one(event, 4), 'big') == int(execution, 16), 'physical event identity differs')
                stamp = pb(one(event, 5))
                need(one(stamp, 1) == 3 and int.from_bytes(one(stamp, 2), 'big') == int(origin['clock_id'], 16),
                     'physical event clock differs')
            observations = [pb(one(pb(one(e, 23)), 1)) for e in events if 23 in e]
            need(observations and all(int.from_bytes(one(o, 1), 'big') == int(summary['device_id'], 16)
                                     for o in observations), 'physical observation device differs')
            if failed and phase == 'Terminal':
                actual = pb(one(observations[-1], 3))
                need(tuple(floating(actual, i) for i in (2, 3, 4)) ==
                     tuple(stored[k] for k in ('x_meters', 'y_meters', 'heading_radians')), 'physical stop pose differs')
                velocity = pb(one(observations[-1], 4))
                need(all(floating(velocity, i) == 0 for i in (2, 3, 4)), 'actual failed stop not stationary')
            log = run([args.episode_replayer, physical / filename], args.output, f'episode-{len(episodes)}')
            for marker in ('runtime=runtime:' + scope[0], 'generation=runtime-generation:' + scope[1],
                           'execution=execution:' + execution, 'episode=episode:' + episode, 'replay=' + phase):
                need(marker in log, 'typed Episode replay identity/phase differs')
            episodes.append({'file': filename, 'phase': phase, 'execution': execution, 'episode': episode})
    need(episodes, 'no original physical outcomes associated')
    formal_results = [r for r in passed_results if r.get('formal_verified')]
    need(len(formal_results) <= 1, 'multiple formal completions')
    for formal in formal_results:
        need(formal['task_completed'] and formal['stationary'] and any(
            r.get('trial_passed') and r['candidate_revision'] == formal['candidate_revision'] and
            r['device_id'] != formal['device_id'] for r in passed_results), 'formal lacks independent passed trial')
    need(before_model == inventory(model) and before_physical == inventory(physical), 'sources changed during replay')
    report = {'verified': True, 'original_task': scope[0], 'original_session': scope[1],
              'model_attempts': attempts, 'model_close': close['payload']['end'],
              'actual_provider': root['payload']['provider'], 'model': root['payload']['model'],
              'reported_tokens': reported_tokens, 'reserved_tokens': request['payload']['admission_tokens'],
              'maximum_tokens': request['payload']['maximum_tokens'],
              'original_budgets': budgets, 'final_recorded_status': statuses[-1],
              'original_physical_episodes': episodes,
              'failed_trials': len(failed_results), 'formal_completion_reported': bool(formal_results),
              'task_success_independently_verified': False,
              'formal_success_path_qualified': False,
              'physical_feedback_joined': True, 'original_candidates': candidate_calls,
              'pending_terminal_proposals': pending, 'all_tool_outcomes_available': not pending,
              'normalized_feedback_round_trips': differences, 'originals_unchanged': True,
              'model_inputs': before_model, 'physical_inputs': before_physical,
              'new_api_calls_during_verification': 0, 'new_execution_during_verification': False,
              'raw_worker_stream_recorded': False, 'cross_task_learning_verified': False,
              'full_vision_complete': False}
    (args.output / 'verification.json').write_text(json.dumps(report, indent=2))
    print(json.dumps({k: v for k, v in report.items() if not k.endswith('_inputs')}, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('model-root', 'model-close', 'task-origin', 'model-directory',
                 'physical-directory', 'supervisor', 'episode-replayer', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--clock', required=True)
    args = parser.parse_args()
    need(__debug__, 'optimized Python is not qualified')
    need(len(args.clock) == 32 and all(c in '0123456789abcdef' for c in args.clock), 'invalid recorder clock')
    need(all(value.is_absolute() for value in vars(args).values() if isinstance(value, Path)), 'absolute paths required')
    os.umask(0o077)
    args.output.mkdir(mode=0o700, exist_ok=False)
    verify(args)


if __name__ == '__main__':
    main()
