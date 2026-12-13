"""Measure macOS physical footprints. Pass a desktop PID and optional service PID."""
import argparse
import ctypes
import json
import subprocess
import sys
import time


class Usage(ctypes.Structure):
    # rusage_info_v2 from the macOS SDK, through ri_diskio_byteswritten.
    _fields_ = [('uuid', ctypes.c_uint8 * 16), ('values', ctypes.c_uint64 * 18)]


def measure(root, processes, library):
    if root not in processes:
        raise ValueError(f'Process {root} is no longer running')
    pending, rows = [root], []
    while pending:
        pid = pending.pop()
        usage = Usage()
        if library.proc_pid_rusage(pid, 2, ctypes.byref(usage)):
            raise OSError(ctypes.get_errno(), f'Could not read footprint of {pid}')
        rows.append({'pid': pid, 'name': processes[pid][1],
                     'footprintBytes': usage.values[7], 'cpuTicks': sum(usage.values[:2])})
        pending.extend(child for child, (parent, _) in processes.items() if parent == pid)
    return {'footprintMiB': round(sum(p['footprintBytes'] for p in rows) / 2**20, 1),
            'processes': rows}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('desktop', type=int)
    parser.add_argument('--service', type=int)
    parser.add_argument('--idle', type=float, default=0)
    args = parser.parse_args()
    if sys.platform != 'darwin':
        parser.error('This measurement requires macOS')
    table = {}
    for line in subprocess.check_output(['ps', '-axo', 'pid=,ppid=,comm='], text=True).splitlines():
        pid, parent, name = line.split(None, 2)
        table[int(pid)] = (int(parent), name.rsplit('/', 1)[-1])
    lib = ctypes.CDLL('/usr/lib/libproc.dylib', use_errno=True)
    result = {'desktop': measure(args.desktop, table, lib)}
    if args.service:
        result['service'] = measure(args.service, table, lib)
    if args.idle:
        clock = ctypes.CDLL('/usr/lib/libSystem.B.dylib').mach_absolute_time
        clock.restype = ctypes.c_uint64
        start = clock()
        time.sleep(args.idle)
        for entry in result.values():
            after = measure(entry['processes'][0]['pid'], table, lib)
            ticks = lambda sample: sum(row['cpuTicks'] for row in sample['processes'])
            entry['cpuPercent'] = round(100 * (ticks(after) - ticks(entry)) / (clock() - start), 2)
    print(json.dumps(result, indent=2))
