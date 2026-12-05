import importlib.util
from pathlib import Path
import tempfile
import unittest

from receipt_traces import FACTORIAL_COLUMNS, FACTORIAL_FIELDS, factorial_roles
spec = importlib.util.spec_from_file_location("factorial_study",Path(__file__).with_name("p01-study.py"))
study=importlib.util.module_from_spec(spec)
spec.loader.exec_module(study)
from study_inputs import (FACTORIAL_RESULT, SHUNT_FACTORIAL_RESULT, SHUNT_FACTORIAL_SCHEMA,
                          compose_batch, factorial_request, neutral_shunt_factorial, study_result_schema)

DOC = (b"simumonde-fictional-native-factorial-v1\nprofile\tfemale\t43\t1.68\t65\n"
       b"initial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\n"
       b"command\t4000\tfixed-virtual-support\t-\n"
       b"sample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t6000\n")


class FactorialReceipt(unittest.TestCase):
    def test_factorial_offline_request_requires_the_same_sampled_fictional_controls(self):
        self.assertEqual(study_result_schema(DOC),FACTORIAL_RESULT)
        self.assertEqual(factorial_request(DOC),(.3,1000,.23,4000,[0,1000,2000,4000,5000,6000],None))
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
        initial,exercise,level,support,grid,_=factorial_request(DOC)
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


    def test_factorial_offline_inputs_keep_reversed_order_and_only_exercise_withdrawal(self):
        doc=DOC.replace(b"command\t1000\texercise-level\t0.23\ncommand\t4000\tfixed-virtual-support\t-\n",
                        b"command\t1000\tfixed-virtual-support\t-\ncommand\t4000\texercise-level\t0.23\ncommand\t6000\texercise-level\t0\n")
        doc+=b"sample-ms\t7000\nsample-ms\t8000\n"
        self.assertEqual(factorial_request(doc),(.3,4000,.23,1000,[0,1000,2000,4000,5000,6000,7000,8000],6000))
        for bad in (doc.replace(b"command\t6000\texercise-level\t0",b"command\t6000\texercise-level\t0.1"),
                    doc.replace(b"sample-ms\t7000\n",b"")):
            with self.assertRaises(ValueError):
                factorial_request(bad)

    def test_shunt_factorial_verified_export_preserves_nine_labeled_channels(self):
        doc = DOC.replace(b"simumonde-fictional-native-factorial-v1", SHUNT_FACTORIAL_SCHEMA).replace(
            b"exercise-level", b"shunt-model-coefficient")
        self.assertEqual(study_result_schema(doc), SHUNT_FACTORIAL_RESULT)
        for invalid in (
            doc.replace(b"shunt-model-coefficient", b"exercise-level"),
            doc.replace(b"shunt-model-coefficient\t0.23", b"shunt-model-coefficient\t0.36"),
            doc.replace(b"fixed-virtual-support\t-", b"fixed-virtual-support\t1"),
        ):
            with self.assertRaises(ValueError):
                study_result_schema(invalid)
        initial, onset, magnitude, support, grid, _ = factorial_request(doc)
        roles = factorial_roles(b"shunt")
        rows = [SHUNT_FACTORIAL_RESULT+b"\tpulse-4.4.0\t5e29e5b\t20\tsample-before-command\tfictional-model-only",
                f"controls\t{initial}\t{onset}\t{magnitude}\t{support}".encode(),
                b"arms\t"+b"\t".join(roles[:4]), b"attribution\tmatched-model-contrast-not-clinical-effect",
                b"columns\tms\tsignal\tunit\t"+b"\t".join(roles)]
        for t in grid:
            for (name, unit), v in zip(FACTORIAL_FIELDS,(.9,75.,43.,6.,8.,.1,100.),strict=True):
                a, b, c, d = (v, v-(0.01 if t > onset else 0), v+(0.01 if t > support else 0),
                              v+(0.006 if t > support else -0.01 if t > onset else 0))
                row = f"{a}\t{b}\t{c}\t{d}\t{b-a}\t{d-c}\t{c-a}\t{d-b}\t{(d-b)-(c-a)}".encode()
                rows.append(b"\t".join((b"observed",str(t).encode(),name,unit,row)))
        native = b"\n".join([*rows, f"complete\t{len(grid)}\tno-patient-treatment-or-outcomes-inferred".encode(),b""])
        self.assertEqual(study.result_body(native,doc),native)
        spec = compose_batch([("sample-a",doc),("sample-b",doc.replace(b"female",b"male"))])
        second = doc.replace(b"female",b"male")
        checked = [("sample-a",doc,native),("sample-b",second,native)]
        exported,n = study.export_batch(spec,checked,["sample-a"],["cardiac-output"])
        self.assertEqual(n,len(grid)*9)
        self.assertIn(b"shunt-with-support",exported)
        self.assertIn(b"authored-model-shunt-not-disease-prognosis",exported)
        self.assertNotIn(b"sample-b",exported)
        # Recomputed hashes and arithmetically correct contrasts do not excuse anticipatory changes.
        wrong = list(rows)
        tokens = wrong[5].split(b"\t")
        tokens[4:] = b"0.9\t0.91\t0.9\t0.91\t0.010000000000000009\t0.010000000000000009\t0.0\t0.0\t0.0".split(b"\t")
        wrong[5] = b"\t".join(tokens)
        forged = b"\n".join([*wrong,*native.splitlines()[-1:],b""])
        ids = {key:"0"*64 for key in study.IDENTITIES}
        with self.assertRaises(ValueError):
            study.decode_receipt(study.canonical(study.receipt(doc,forged,ids)))
        with self.assertRaises(ValueError):
            study.export_batch(spec,checked,["sample-a"],["unknown-vital"])

    def test_neutral_shunt_factorial_is_bound_to_the_same_authored_commands(self):
        doc = (b"simumonde-fictional-experiment-v1\nprofile\tmale\t39\t1.76\t72\n"
               b"model\tpulmonary-shunt-support-factors-v1\nparameter\tshunt-withdrawal-ms\t52000\n"
               b"parameter\tshunt-onset-ms\t10000\nparameter\tshunt-model-coefficient\t0.27\n"
               b"parameter\tsupport-ms\t3000\nparameter\tinitial-fibrosis\t0.24\n"
               b"sample-ms\t0\nsample-ms\t3000\nsample-ms\t6000\nsample-ms\t10000\n"
               b"sample-ms\t28000\nsample-ms\t52000\nsample-ms\t68000\nsample-ms\t92000\n")
        authored = neutral_shunt_factorial(doc)
        self.assertIn(b"command\t3000\tfixed-virtual-support\t-\n"
                      b"command\t10000\tshunt-model-coefficient\t0.27\n"
                      b"command\t52000\tshunt-model-coefficient\t0\n", authored)
        self.assertEqual(study_result_schema(doc), SHUNT_FACTORIAL_RESULT)
        self.assertEqual(factorial_request(doc), factorial_request(authored))
        for bad in (
            doc.replace(b"shunt-model-coefficient",b"cancer-stage"),
            doc.replace(b"support-ms\t3000",b"support-ms\t3e3"),
            doc.replace(b"support-ms\t3000",b"support-ms\t10000"),
            doc.replace(b"shunt-withdrawal-ms\t52000",b"shunt-withdrawal-ms\t0"),
        ):
            with self.assertRaises(ValueError):
                study_result_schema(bad)


if __name__=="__main__":
    unittest.main()
