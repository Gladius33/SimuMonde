import importlib.util
from pathlib import Path
import tempfile
import unittest

from receipt_traces import FACTORIAL_COLUMNS, FACTORIAL_FIELDS
spec = importlib.util.spec_from_file_location("factorial_study",Path(__file__).with_name("p01-study.py"))
study=importlib.util.module_from_spec(spec)
spec.loader.exec_module(study)
from study_inputs import FACTORIAL_RESULT, factorial_request, study_result_schema

DOC = (b"simumonde-fictional-native-factorial-v1\nprofile\tfemale\t43\t1.68\t65\n"
       b"initial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\n"
       b"command\t4000\tfixed-virtual-support\t-\n"
       b"sample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t6000\n")


class FactorialReceipt(unittest.TestCase):
    def test_factorial_offline_request_requires_the_same_sampled_fictional_controls(self):
        self.assertEqual(study_result_schema(DOC),FACTORIAL_RESULT)
        self.assertEqual(factorial_request(DOC),(.3,1000,.23,4000,[0,1000,2000,4000,5000,6000]))
        for bad in (
            DOC.replace(b"fixed-virtual-support\t-",b"treatment\t-"),
            DOC.replace(b"fixed-virtual-support\t-",b"fixed-virtual-support\t1"),
            DOC.replace(b"sample-ms\t2000\n",b""),
            DOC.replace(b"sample-ms\t5000\n",b""),
            DOC.replace(b"exercise-level\t0.23",b"exercise-level\t0"),
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                study_result_schema(bad)


    def test_factorial_offline_receipt_rejects_rehashed_bad_contrast_or_scope(self):
        initial,exercise,level,support,grid=factorial_request(DOC)
        head=(FACTORIAL_RESULT+b"\tpulse-4.4.0\t5e29e5b\t20\tsample-before-command\tfictional-model-only")
        lines=[head,f"controls\t{initial}\t{exercise}\t{level}\t{support}".encode(),
               b"arms\treference\texercise-only\tvirtual-support-only\tboth",
               b"attribution\tmatched-model-contrast-not-clinical-effect",FACTORIAL_COLUMNS]
        for t in grid:
            differences=(0.0,0.0,0.0,0.0) if t<=exercise else (
                (0.0,0.001,0.0,0.001) if t<=support else (0.0,0.001,0.002,0.0025))
            for (name,unit),base in zip(FACTORIAL_FIELDS,(.9,75.,43.,6.,8.,.1,100.),strict=True):
                a,b,c,d=tuple(base+v for v in differences)
                expected=(a,b,c,d,b-a,d-c,c-a,d-b,(d-b)-(c-a))
                lines.append(b"\t".join((b"observed",str(t).encode(),name,unit,
                                             *(str(v).encode() for v in expected))))
        lines.extend((f"complete\t{len(grid)}\tno-patient-treatment-or-outcomes-inferred".encode(),b""))
        raw=b"\n".join(lines)
        idents={key:"0"*64 for key in study.IDENTITIES}
        self.assertEqual(study.result_body(raw,DOC),raw)
        changed=list(lines)
        fields=changed[5].split(b"\t")
        fields[6]=b"0.999"
        changed[5]=b"\t".join(fields)
        with tempfile.TemporaryDirectory() as work:
            f=Path(work)/"receipt.json"
            good=study.receipt(DOC,raw,idents)
            f.write_bytes(study.canonical(good))
            self.assertEqual(study.read_receipt(f)[2],raw)
            for bad in (b"\n".join(changed),raw.replace(b"no-patient-treatment-or-outcomes-inferred",b"therapy-claimed")):
                f.write_bytes(study.canonical(study.receipt(DOC,bad,idents)))
                with self.assertRaises(ValueError):
                    study.read_receipt(f)


if __name__=="__main__":
    unittest.main()
