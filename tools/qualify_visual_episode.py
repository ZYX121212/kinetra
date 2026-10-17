#!/usr/bin/env python3
"""Qualify one fresh frozen-RGB simulation through existing native executables.

This is an offline qualification entry point, not an Agent adapter or hardware
controller. It never builds binaries or derives trust from the archive under test.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import time

MAX_LOG_BYTES = 32 * 1024 * 1024
MAX_RECORDING_FILES = 64
MAX_RECORDING_BYTES = 32 * 1024 * 1024


class QualificationError(Exception):
    """A failed stage cannot establish a qualification result."""


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(65536), b''):
            value.update(chunk)
    return value.hexdigest()


def group_exists(pid):
    try:
        os.killpg(pid, 0)
        return True
    except ProcessLookupError:
        return False


def stop_group(process):
    # Each command owns its new POSIX process group; never target another group.
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    process.wait(timeout=5)


def run_stage(directory, name, argv, timeout, records):
    stdout = directory / (name + '.stdout.log')
    stderr = directory / (name + '.stderr.log')
    entry = {'stage': name, 'argv': [str(value) for value in argv],
             'stdout': str(stdout), 'stderr': str(stderr)}
    records.append(entry)
    start = time.monotonic()
    with stdout.open('xb') as out, stderr.open('xb') as err:
        process = subprocess.Popen(entry['argv'], stdout=out, stderr=err,
                                   start_new_session=True, stdin=subprocess.DEVNULL)
        entry['process_group'] = process.pid
        try:
            while process.poll() is None:
                if stdout.stat().st_size + stderr.stat().st_size > MAX_LOG_BYTES:
                    raise QualificationError(name + ': bounded log capacity exceeded')
                if time.monotonic() - start >= timeout:
                    raise QualificationError(name + ': stage timeout')
                time.sleep(0.05)
            entry['exit_code'] = process.returncode
            if group_exists(process.pid):
                raise QualificationError(name + ': descendants remain after command exit')
            if stdout.stat().st_size + stderr.stat().st_size > MAX_LOG_BYTES:
                raise QualificationError(name + ': bounded log capacity exceeded')
            if process.returncode:
                raise QualificationError(name + ': nonzero exit ' + str(process.returncode))
        except BaseException as primary:
            try:
                stop_group(process)
                entry['group_present_after_cleanup'] = group_exists(process.pid)
                entry['exit_code'] = process.returncode
            except (OSError, subprocess.SubprocessError) as cleanup:
                entry['cleanup_error'] = str(cleanup)
                raise QualificationError(str(primary) + '; cleanup: ' + str(cleanup)) from primary
            raise
        finally:
            entry['elapsed_seconds'] = time.monotonic() - start
            entry['stdout_sha256'] = digest(stdout)
            entry['stderr_sha256'] = digest(stderr)
    return stdout


def single_line(path, prefix):
    with path.open() as source:
        lines = [line.rstrip('\n') for line in source if line.startswith(prefix)]
    if len(lines) != 1:
        raise QualificationError('expected exactly one ' + prefix + ' result')
    return lines[0]


def require_fields(line, fields):
    tokens = line.split()
    if any(field not in tokens for field in fields):
        raise QualificationError('missing result fields: ' + line)


def recording_inventory(directory):
    result = {}
    total = 0
    entries = 0
    for root, directories, files in os.walk(directory, followlinks=False):
        entries += len(directories) + len(files)
        if entries > MAX_RECORDING_FILES:
            raise QualificationError('recording exceeds finite entry budget')
        for name in directories + files:
            if (Path(root) / name).is_symlink():
                raise QualificationError('recording contains a symbolic link')
        for name in files:
            path = Path(root) / name
            if not path.is_file():
                raise QualificationError('recording contains a non-file entry')
            total += path.stat().st_size
            if total > MAX_RECORDING_BYTES or len(result) >= MAX_RECORDING_FILES:
                raise QualificationError('recording exceeds finite qualification budget')
            result[str(path.relative_to(directory))] = digest(path)
    if not result:
        raise QualificationError('recording is empty')
    return result


def verify_events(path, expected_generation, expected_execution, expected_physical):
    header = single_line(path, 'runtime=')
    require_fields(header, ['visual_replay=Completed', 'verification=Some(Verified)',
                           'scope=world-calibration-physical',
                           'model_deployment=verified_original_interval',
                           'generation=' + expected_generation, 'execution=' + expected_execution])
    counts = {}
    for stream, field in [('World', 'world_events'), ('Calibration', 'calibration_events'),
                          ('Physical', 'physical_events')]:
        match = re.search(r'(?:^| )' + field + r'=(\d+)(?: |$)', header)
        if not match:
            raise QualificationError('missing event count')
        counts[stream] = int(match.group(1))
    if counts['Physical'] != expected_physical:
        raise QualificationError('supervisor and SDK physical counts differ')
    if counts['World'] != 3 or counts['Calibration'] != 1 or not 0 < counts['Physical'] <= 4096:
        raise QualificationError('unexpected finite stream capacities')
    sequences = dict.fromkeys(counts, 0)
    fields = ['event_id=', 'episode=', 'execution=', 'recorded_clock=',
              'recorded_nanos=', 'evidence_clock=', 'evidence_nanos=', 'kind=', 'payload=']
    last_stream_index = -1
    ordering = 0
    last_line = ''
    with path.open() as source:
        for raw in source:
            line = raw.rstrip('\n')
            last_line = line
            if line == 'events_order=original_per_stream clocks=original cross_stream_order=not_inferred':
                ordering += 1
            if not line.startswith('event_stream='):
                continue
            match = re.match(r'event_stream=(World|Calibration|Physical) sequence=(\d+) ', line)
            if not match or any(field not in line for field in fields):
                raise QualificationError('incomplete original event row')
            stream, sequence = match.group(1), int(match.group(2))
            index = ['World', 'Calibration', 'Physical'].index(stream)
            if sequence != sequences[stream] or index < last_stream_index:
                raise QualificationError('original producer order is incomplete')
            sequences[stream] += 1
            last_stream_index = index
    if sequences != counts or ordering != 1 or last_line != 'events_complete=true original_events=' + str(sum(counts.values())):
        raise QualificationError('missing complete original event tail')
    return counts


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ['supervisor', 'worker', 'sdk', 'trust', 'library', 'model', 'rgb', 'report-directory']:
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--timeout-seconds', type=float, default=45)
    args = parser.parse_args()
    if os.name != 'posix':
        parser.error('qualification requires POSIX process-group ownership')
    if not 1 <= args.timeout_seconds <= 120:
        parser.error('timeout must be finite and between 1 and 120 seconds')
    for name in ['supervisor', 'worker', 'sdk', 'trust', 'library', 'model', 'rgb']:
        path = getattr(args, name)
        if not path.is_absolute() or not path.is_file() or path.stat().st_size == 0:
            parser.error(name + ' must be an absolute nonempty file')
        if name in ['supervisor', 'worker', 'sdk'] and not os.access(path, os.X_OK):
            parser.error(name + ' must be executable')
    if not args.report_directory.is_absolute() or not args.report_directory.parent.is_dir():
        parser.error('report directory must be absolute with an existing parent')
    if os.path.lexists(args.report_directory):
        parser.error('report directory must not already exist')
    return args


def qualify(args, report):
    directory = args.report_directory
    recording = directory / 'recording'
    inputs = {str(getattr(args, name)): digest(getattr(args, name)) for name in
              ['supervisor', 'worker', 'sdk', 'trust', 'library', 'model', 'rgb']}
    report['input_sha256'] = inputs
    launch = run_stage(directory, 'supervisor', [args.supervisor, '--vision-sim', args.worker,
                       args.trust, args.library, args.model, args.rgb, recording],
                       args.timeout_seconds, report['stages'])
    require_fields(single_line(launch, 'visual_recording='),
                   ['exit=Clean', 'reaped=true', 'stream_complete=true', 'final_ack=true'])
    physical = single_line(launch, 'visual_execution=')
    require_fields(physical, ['visual_execution=Verified', 'stationary=true'])
    match = re.search(r'(?:^| )generation=runtime-generation:([0-9a-f]{32})(?: |$)', physical)
    if not match:
        raise QualificationError('missing original generation')
    generation = 'runtime-generation:' + match.group(1)
    execution = re.search(r'(?:^| )execution=(execution:[0-9a-f]{32})(?: |$)', physical)
    count = re.search(r'(?:^| )events=(\d+)(?: |$)', physical)
    if not execution or not count:
        raise QualificationError('missing original execution/count')
    report['generation'] = generation
    report['execution'] = execution.group(1)
    before = recording_inventory(recording)
    report['recording_sha256'] = before
    if before.get('template.pb') != inputs[str(args.trust)]:
        raise QualificationError('independent launch template changed')
    viewer = run_stage(directory, 'original-events', [args.sdk, '--visual', recording / 'visual-episode.pb',
                       '--trust', recording / 'simulation.pb', '--deployment', recording / 'attempts/deployment.stream',
                       '--attempt', recording / 'attempts/attempt-0/result.pb', '--events'],
                       args.timeout_seconds, report['stages'])
    report['event_counts'] = verify_events(viewer, generation, execution.group(1), int(count.group(1)))
    rerun = run_stage(directory, 'native-replay', [args.worker, '--vision-sim-replay',
                      recording / 'simulation.pb', args.library, args.model, recording],
                      args.timeout_seconds, report['stages'])
    require_fields(single_line(rerun, 'native_replay='), ['native_replay=verified', 'raw_input=verified',
                   'raw_output=verified', 'complete_probability_bits=4096', 'projection=verified',
                   'historical_time=preserved', 'archived_physical_phase=Completed',
                   'model_deployment=not_evaluated', 'native_unload=confirmed', 'new_execution=unavailable'])
    if before != recording_inventory(recording) or any(digest(Path(p)) != h for p, h in inputs.items()):
        raise QualificationError('qualification inputs or original recording changed')
    report['inputs_and_recording_unchanged'] = True
    report['scope'] = 'frozen RGB simulation; actual supervised action; independent SDK original deployment/events; native historical reproduction; no hardware or public Agent qualification'


def main():
    args = arguments()
    args.report_directory.mkdir(mode=0o700)
    report = {'qualified': False, 'stages': [],
              'tool_sha256': digest(Path(__file__)), 'platform': list(os.uname())}
    status = 2
    try:
        qualify(args, report)
        report['qualified'] = True
        status = 0
    except (QualificationError, OSError, subprocess.SubprocessError) as error:
        report['error'] = str(error)
    finally:
        with (args.report_directory / 'qualification.json').open('x') as output:
            json.dump(report, output, indent=2, sort_keys=True)
            output.write('\n')
    if status:
        print('qualification failed; original logs: ' + str(args.report_directory), file=sys.stderr)
    else:
        print('visual episode qualified; original logs: ' + str(args.report_directory))
    return status


if __name__ == '__main__':
    sys.exit(main())
