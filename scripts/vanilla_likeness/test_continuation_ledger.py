import unittest
from continuation_ledger import parse
class LedgerTest(unittest.TestCase):
    def test_sequential_nocapture(self):
        r,p,c=parse(['test vanilla_likeness::a ... diagnostic','ok','test vanilla_likeness::b ... ',"thread 'vanilla_likeness::b' (2) panicked at fixture.rs:1:2:",'PRECONDITION: fixture','','FAILED','test result: FAILED. 1 passed; 1 failed; 0 ignored;'])
        self.assertEqual(r,{'vanilla_likeness::a':'passed','vanilla_likeness::b':'failed'})
        self.assertEqual(p['vanilla_likeness::b']['excerpt'],['PRECONDITION: fixture'])
    def test_unobserved_never_passes(self):
        with self.assertRaises(ValueError):parse(['test result: ok. 1 passed; 0 failed; 0 ignored;'])
    def test_truncated_rejected(self):
        with self.assertRaises(ValueError):parse(['test vanilla_likeness::a ... ok'])
    def test_interleaved_rejected(self):
        with self.assertRaises(ValueError):parse(['test vanilla_likeness::a ... message','test vanilla_likeness::b ... ok','ok','test result: ok. 2 passed; 0 failed; 0 ignored;'])
if __name__=='__main__':unittest.main()
