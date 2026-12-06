"""Portable contract checks for separate quiet traces; no provider required."""
import importlib.util
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from quiet_pair_contract import COLUMNS, PAIR, PROVIDERS, READY, check_pair, check_ready, plan_offsets

spec = importlib.util.spec_from_file_location("quiet_pair_cli", Path(__file__).with_name("p01-quiet-pair.py"))
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)

REQUEST = (b"simumonde-fictional-experiment-v1\nprofile\tfemale\t38\t1.68\t62\nmodel\tquiet-respiratory-grid-v1\n"
           b"posture\tunspecified\nsample-ms\t0\nsample-ms\t20\nsample-ms\t1000\n")


def envelope(header, bodies):
    result = header+b"\n"
    for provider, body in zip(PROVIDERS,bodies,strict=True):
        result += b"provider\t"+provider+b"\t"+str(len(body)).encode()+b"\n"+body
    return result


def trace(provider, revision, origin, measurements):
    head = (b"simumonde-api-quiet-respiratory-grid-v1\t"+provider+b"\t"+revision+
            b"\tposture-unspecified\tinstantaneous-modeled-values\tclinical-use-unsupported\n")
    return head+COLUMNS+b"\n"+b"".join(
        f"{at}\t{origin+at/1000}\t{measurements}\n".encode() for at in (0,20,1000))+b"complete\t1000\n"


def admitted():
    pulse=trace(PROVIDERS[0], b"5e29e5b", 50, "12\t500\t6")
    bio=trace(PROVIDERS[1], b"4195c28b", 0, "15\t500\t7.5")
    return pulse,bio


def options(action, **extra):
    native = dict.fromkeys(tool.NATIVE)
    if action != "verify":
        native = dict.fromkeys(native, Path("not read by shape tests"))
        native.update(rust_sha256="a"*64,pulse_sha256="b"*64,biogears_sha256="c"*64,manifest_sha256="d"*64)
    return SimpleNamespace(**(dict(action=action,request=None,receipt=None,receipt_sha256=None)|native|extra))


class QuietPair(unittest.TestCase):
    def test_quiet_pair_refuses_swapped_tails_wrong_clocks_or_combined_scope(self):
        p,b=admitted()
        self.assertEqual(check_pair(REQUEST,envelope(PAIR,(p,b))),{
            "sample_pairs":3,"provider_revisions":{"pulse-4.4.0":"5e29e5b","biogears-8.2.0":"4195c28b"}})
        for malformed in (envelope(PAIR,(b,p)),envelope(PAIR,(p,b))+b"extra\n",
                          envelope(PAIR,(p,b.replace(b"0.02",b"0.03"))),
                          envelope(PAIR,(p,b.replace(b"\t7.5\n",b"\t8\n"))),
                          envelope(PAIR.replace(b"not-combined",b"combined"),(p,b)),
                          envelope(PAIR,(p,b.replace(b"complete\t1000",b"complete\t20"))),
                          envelope(PAIR,(p,b)).replace(b"provider\tbiogears",b"provider\tpulse   ")):
            with self.subTest(malformed=malformed[:72]), self.assertRaises(ValueError):
                check_pair(REQUEST,malformed)
        for request in (REQUEST.replace(b"unspecified",b"seated"),REQUEST.replace(b"1000",b"1021"),
                        REQUEST.replace(b"profile\tfemale",b"profile\tunknown"),REQUEST.replace(b"\t38\t",b"\t90\t")):
            with self.assertRaises(ValueError):
                plan_offsets(request)

    def test_paired_readiness_requires_both_installed_separate_drivers(self):
        parts=tuple(
            b"simumonde-native-study-readiness-v1\t"+p+b"\tquiet-respiratory-grid\tquiet-respiratory-grid"
            b"\tnative-contract-verified\tno-model-executed\n" for p in PROVIDERS)
        check_ready(envelope(READY, parts))
        for bad in (envelope(READY,(parts[0],parts[1].replace(b"verified", b"missing"))),
                    envelope(PAIR,parts),envelope(READY,parts[::-1])):
            with self.assertRaises(ValueError):
                check_ready(bad)

    def test_http_pair_response_closes_the_real_library_interface_on_success_or_refusal(self):
        class Connection:
            def __init__(self,status):
                self.status=status
                self.closed=False

            def request(self, method, path, body, headers):
                self.method, self.path, self.body, self.headers=method,path,body,headers

            def getresponse(self):
                return SimpleNamespace(status=self.status, read=lambda _: b"ok",
                                       getheader=lambda k:{"Cache-Control":"no-store","Content-Length":"2"}[k])

            def close(self):
                self.closed=True

        for status in (200, 409):
            item=Connection(status)
            with patch.object(tool,"HTTPConnection",return_value=item) as make:
                if status==200:
                    self.assertEqual(tool.response(1234,"opaque","run",REQUEST),b"ok")
                else:
                    with self.assertRaises(ValueError):
                        tool.response(1234,"opaque","run",REQUEST)
                make.assert_called_once_with("127.0.0.1",1234,timeout=240)
            self.assertTrue(item.closed)
            self.assertEqual(item.headers["Authorization"],"Bearer opaque")
    def test_receipt_recomputes_without_overwrite_and_verify_never_starts_native(self):
        expected = envelope(PAIR, admitted())
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work); request=folder/"request.tsv"; receipt=folder/"receipt.json"
            request.write_bytes(REQUEST)
            with patch.object(tool,"run_pair",return_value=expected) as runner:
                cap=json.loads(tool.run(options("capture",request=request,receipt=receipt)))
                self.assertEqual(runner.call_count,1)
                raw=receipt.read_bytes(); pin=tool.digest(raw)
                self.assertEqual(pin,cap["receipt_sha256"])
                proof=json.loads(tool.run(options("verify",receipt=receipt,receipt_sha256=pin)))
                self.assertFalse(proof["native_executed"])
                self.assertEqual(runner.call_count,1)
                with self.assertRaises(ValueError):
                    tool.run(options("verify",receipt=receipt,receipt_sha256=pin,pulse=Path("inert")))
                with self.assertRaises(ValueError):
                    tool.run(options("capture",request=request,receipt=receipt))
                with self.assertRaises(ValueError):
                    tool.run(options("recompute",receipt=receipt,receipt_sha256=pin,pulse_sha256="e"*64))
                self.assertEqual(runner.call_count,1)
                result=json.loads(tool.run(options("recompute",receipt=receipt,receipt_sha256=pin)))
                self.assertTrue(result["native_executed"])
                runner.return_value=envelope(PAIR,(admitted()[0],admitted()[1].replace(b"15\t500\t7.5",b"14\t500\t7")))
                with self.assertRaises(ValueError):
                    tool.run(options("recompute",receipt=receipt,receipt_sha256=pin))
                self.assertEqual(receipt.read_bytes(),raw)
                with self.assertRaises(ValueError):
                    tool.verified(raw,"0"*64)
                forged=json.loads(raw)
                forged["sample_pairs"]+=1
                body=tool.canonical(forged)
                with self.assertRaises(ValueError):
                    tool.verified(body,tool.digest(body))


if __name__=="__main__":
    unittest.main()
