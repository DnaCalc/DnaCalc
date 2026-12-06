import os
import subprocess
import sys
import unittest

import mpmath as mp

import reference as ref


class ReferenceTests(unittest.TestCase):
    def test_midpoint_uses_nearest_even(self):
        true = 1 + mp.mpf(2) ** -53
        adjacent = 1 + 2 ** -52
        self.assertEqual(ref.numeric_class(true, 1.0, adjacent)[0], 'ours-wrong')
        self.assertEqual(ref.numeric_class(true, adjacent, 1.0)[0], 'excel-quirk')

    def test_spacing_uses_true_binade_below_power_of_two(self):
        true = 1 - mp.mpf(2) ** -55
        self.assertEqual(ref.ulps_from(true, 1.0), mp.mpf('0.25'))

    def test_zero_and_subnormals_have_defined_spacing(self):
        smallest = 2.0 ** -1074
        self.assertEqual(ref.ulps_from(0, smallest), 1)
        self.assertEqual(ref.numeric_class(0, 0.0, smallest)[0], 'ours-wrong')

    def test_rounding_subnormal_avoids_double_rounding(self):
        true = mp.ldexp(mp.mpf('0.5000000000000000001'), -1074)
        self.assertEqual(ref.numeric_class(true, 2.0 ** -1074, 0.0)[0], 'ours-wrong')

    def test_small_beta_cdf_uses_the_small_tail(self):
        x = mp.mpf(2) ** -300
        self.assertEqual(ref.beta_lower(1, 1, x), x)
        self.assertTrue(mp.almosteq(ref.beta_lower(2, 3, mp.mpf('0.75')),
                                       mp.mpf('0.94921875')))

    def test_reflected_beta_keeps_a_tiny_cdf(self):
        x = 1 - mp.ldexp(1, -52)
        shape = mp.ldexp(1, -300)
        expected = -mp.expm1(shape * mp.log1p(-x) + mp.log1p(shape * x))
        actual = ref.beta_lower(2, shape, x)
        self.assertTrue(mp.almosteq(actual, expected, rel_eps=mp.mpf('1e-50'), abs_eps=0))

    def test_rate_solves_the_balance_equation(self):
        ref.X0 = 0.99
        self.assertEqual(float(ref.R['RATE'](2, 0, -1, 4)), 1)

    def test_rate_proves_a_balance_has_no_real_root(self):
        with self.assertRaises(ref.NoRealReference):
            ref.R['RATE'](-0.01, 0, -100, -1)
        with self.assertRaises(ref.NoRealReference):
            ref.R['RATE'](-0.01, -1e-30, 100, -1e-50, 1)

    def test_mirr_discounts_financed_and_reinvested_cash_flows(self):
        result = ref.R['MIRR']([-100.0, 0.0, 121.0], 0.05, 0.08)
        self.assertTrue(mp.almosteq(result, mp.mpf('0.1')))

    def test_dollar_fractions_scale_by_the_power_of_ten_at_least_the_denominator(self):
        # The documented examples, and 10^ceil(log10(d)): a power-of-ten denominator scales by itself.
        self.assertEqual(ref.R['DOLLARFR'](1.125, 16), mp.mpf(102) / 100)
        self.assertEqual(ref.R['DOLLARFR'](-1.125, 16.9), -mp.mpf(102) / 100)
        self.assertEqual(ref.R['DOLLARFR'](1.5, 10), mp.mpf('1.5'))
        self.assertEqual(ref.R['DOLLARDE'](1.5, 10), mp.mpf('1.5'))
        self.assertEqual(ref.R['DOLLARDE'](1.25, 32), 1 + mp.mpf(25) / 32)
        with self.assertRaises(ValueError):
            ref.R['DOLLARFR'](1.5, 0.5)

    def test_dollarfr_midpoint_is_an_exact_tie(self):
        # w111extended DOLLARFR-00589: the quotient lies exactly halfway between two doubles.
        x, d = ref.b2f(0x3ffeebd78b6d9b26), ref.b2f(0x403fc5b338dad694)
        true = ref.R['DOLLARFR'](x, d)
        self.assertEqual(ref.ulps_from(true, ref.b2f(0x3ff4a026a8a9a86a)), mp.mpf('0.5'))
        self.assertEqual(ref.numeric_class(true, ref.b2f(0x3ff4a026a8a9a86a),
                                           ref.b2f(0x3ff4a026a8a9a86b))[0], 'ours-wrong')

    def test_summary_reads_distances_beyond_decimal_exponents(self):
        # A reference of 10^-(10^300) published with mp.nstr has an exponent Decimal refuses.
        import summarize
        from decimal import Decimal
        self.assertEqual(summarize.distance('2.5'), Decimal('2.5'))
        self.assertEqual(summarize.distance('4.89e-215289108419454620071353086859'), 0)
        self.assertEqual(summarize.distance('4.89e+215289108419454620071353086859'), Decimal('Infinity'))

    def test_summary_reads_a_table_with_a_long_array_argument(self):
        # FORECAST.ETS.SEASONALITY rows carry arrays longer than csv's default 131072-byte field.
        import summarize
        import tempfile
        from pathlib import Path
        with tempfile.TemporaryDirectory() as tmp:
            header = 'id\targs\texcel\tours\treference\texcel_ulp\tours_ulp\tclass\tdetail\tsource\tresult_index\treading\n'
            args = '[' + ', '.join(['"0x3ff0000000000000"'] * 10000) + ']'
            row = f'r1\t{args}\t0x4010000000000000\t0x4014000000000000\t\t\t\tno-reference\t\ts\tnull\t{{}}\n'
            Path(tmp, 'F.tsv').write_text(header + row, encoding='utf-8')
            summarize.summarize(Path(tmp), None)
            self.assertIn('F\t1\t0\t0\t0\tno-reference=1', Path(tmp, 'summary.tsv').read_text())

    def test_error_functions_and_acot(self):
        self.assertEqual(ref.R['ERF.PRECISE'](0.5), mp.erf(mp.mpf('0.5')))
        self.assertEqual(ref.R['ERF'](0.5), mp.erf(mp.mpf('0.5')))
        self.assertEqual(ref.R['ERF'](0.5, 1.0), mp.erf(1) - mp.erf(mp.mpf('0.5')))
        self.assertEqual(ref.R['ERFC.PRECISE'](2.0), mp.erfc(2))
        # ACOT is in (0, pi): a negative argument lands above pi/2.
        self.assertTrue(mp.almosteq(ref.R['ACOT'](-1.0), 3 * mp.pi / 4))
        self.assertEqual(ref.R['ACOT'](0.0), mp.pi / 2)

    def test_tests_ranks_and_depreciation(self):
        # Z.TEST: 1 - Phi((mean - x) / (sigma / sqrt(n))), sigma the sample deviation when omitted.
        self.assertTrue(mp.almosteq(ref.R['Z.TEST']([[1.0], [2.0], [3.0]], 2.0, 1.0), mp.mpf('0.5')))
        z = (2 - 1) / (1 / mp.sqrt(3))
        self.assertTrue(mp.almosteq(ref.R['ZTEST']([[1.0], [2.0], [3.0]], 1.0), 1 - mp.ncdf(z)))
        # Paired T.TEST with a constant difference d has t = infinity: p = 0; equal samples give p = 1.
        self.assertTrue(mp.almosteq(ref.R['T.TEST']([1.0, 2.0, 4.0], [1.0, 2.0, 4.0], 2.0, 2.0), 1))
        t = mp.mpf(-1) / (mp.sqrt(mp.mpf(1) / 3 + mp.mpf(1) / 3))  # means 2 and 3, variances 1
        p2 = ref.R['T.TEST']([1.0, 2.0, 3.0], [2.0, 3.0, 4.0], 2.0, 2.0)
        self.assertTrue(mp.almosteq(p2, 2 * (1 - ref._tcdf(abs(t), 4)), rel_eps=mp.mpf('1e-40')))
        self.assertTrue(mp.almosteq(ref.R['T.TEST']([1.0, 2.0, 3.0], [2.0, 3.0, 4.0], 2.0, 3.0), p2,
                                    rel_eps=mp.mpf('1e-40')))  # equal variances and sizes: Welch df is 4
        # PERCENTRANK.INC: rank 1 of 0..3 is 1/3, truncated to 3 digits; between values it interpolates.
        self.assertEqual(ref.R['PERCENTRANK.INC']([[1.0], [2.0], [3.0], [4.0]], 2.0), mp.mpf('0.333'))
        self.assertEqual(ref.R['PERCENTRANK']([[1.0], [2.0], [3.0], [4.0]], 2.5, 2.0), mp.mpf('0.5'))
        self.assertEqual(ref.R['PERCENTRANK.EXC']([[1.0], [2.0], [3.0], [4.0]], 2.0), mp.mpf('0.4'))
        # DB: the rate is rounded to three decimals; the first year is prorated by month.
        rate = mp.mpf('0.369')  # 1 - (100000/1000000)^(1/5) = 0.36904..
        self.assertTrue(mp.almosteq(ref.R['DB'](1000000.0, 100000.0, 5.0, 1.0, 7.0), 1000000 * rate * 7 / 12))
        # PRICEDISC on 30/360 over 2020: 100 - d * 100 * 360/360, d the double nearest 0.05.
        self.assertEqual(ref.R['PRICEDISC'](43831.0, 44197.0, 0.05, 100.0, 0.0), 100 - mp.mpf(0.05) * 100)

    def test_pylib_dirs_reads_both_spellings(self):
        argv = ['t', 'o', '--pylib', '/a', '--pylib=/b', '--jobs', '2']
        self.assertEqual(ref.pylib_dirs(argv), ['/a', '/b'])
        self.assertEqual(ref.pylib_dirs(['t', '--pylib']), [])

    def test_isolated_run_finds_mpmath_in_a_pylib(self):
        # python3 -I ignores PYTHONPATH, as the xtask runner starts it (dc-32w1c).
        pylib = os.path.dirname(os.path.dirname(os.path.abspath(mp.__file__)))
        script = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'reference.py')
        done = subprocess.run([sys.executable, '-I', script, '--help', '--pylib', pylib],
                              capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn('--pylib', done.stdout)


if __name__ == '__main__':
    unittest.main()
