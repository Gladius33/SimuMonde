#!/usr/bin/env python3
"""Capture or recompute fictional, independent exercise response traces via local HTTP."""
import importlib.util
from pathlib import Path

from exercise_pair_contract import check_pair, check_ready, plan

spec = importlib.util.spec_from_file_location("_p01_paired_driver", Path(__file__).with_name("p01-quiet-pair.py"))
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)
EXERCISE = driver.Contract(
    "simumonde-fictional-independent-exercise-receipt-v1",
    "within-provider-fictional-exercise-observations-not-clinical-validation",
    plan, check_ready, check_pair,
)


if __name__ == "__main__":
    driver.main(EXERCISE, __doc__)
