"""Small report/CLI contracts; not a performance acceptance run."""
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tests'))
import loadtest


class LoadReportContracts(unittest.TestCase):
    def test_measured_phases_exclude_warmup(self):
        result = loadtest.run('A', secs=0.05)
        self.assertLessEqual(result['prof']['total'], result['simulation_seconds'])
        self.assertGreater(result['prof']['total'], 0)
        self.assertGreater(result['enemies'], 0)
        self.assertGreater(result['pb'], 0)
        self.assertAlmostEqual(result['total'], result['simulation_seconds'] + result['snapshot_seconds'])

    def test_json_and_separate_profile(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / 'result.json'
            profile = Path(tmp) / 'profile'
            proc = subprocess.run([sys.executable, '-X', 'utf8', str(ROOT / 'tests/loadtest.py'),
                                   'A', '--secs', '.05', '--repeat', '2', '--profile',
                                   '--json', str(output), '--cprofile', str(profile)],
                                  cwd=ROOT, capture_output=True, text=True, encoding='utf-8')
            self.assertEqual(proc.returncode, 0, proc.stderr)
            report = json.loads(output.read_text(encoding='utf-8'))
            self.assertEqual(report['tick_hz'], 64)
            self.assertEqual(report['seed'], 7)
            self.assertFalse(report['instrumented'])
            self.assertEqual(len(report['results']), 2)
            self.assertEqual([r['repeat'] for r in report['results']], [1, 2])
            self.assertTrue((profile / 'A.prof').exists())
            self.assertIn('cumulative', (profile / 'A.txt').read_text(encoding='utf-8'))
            self.assertIn('NOT timing acceptance', proc.stdout)

    def test_default_scenarios(self):
        self.assertEqual(loadtest.parse_args([]).scenarios, [])
        self.assertEqual(loadtest.parse_args(['B', '--mixed-build']).scenarios, ['B'])

    def test_invalid_duration(self):
        proc = subprocess.run([sys.executable, str(ROOT / 'tests/loadtest.py'), 'A', '--secs', 'nan'],
                              cwd=ROOT, capture_output=True)
        self.assertNotEqual(proc.returncode, 0)


if __name__ == '__main__':
    unittest.main()
