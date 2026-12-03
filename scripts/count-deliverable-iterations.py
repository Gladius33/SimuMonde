#!/usr/bin/env python3
"""Read-only output of SimuMonde's deliverable iteration ledger."""
import argparse
import csv
import json
from pathlib import Path
import re

SCOPES = (
    ("M", "Socle"),
    ("P01", "Médical"),
    ("P02", "Économie"),
    ("P03", "Territoire et mobilité"),
    ("P04", "Social et démographie"),
    ("P05", "Agriculture et environnement"),
    ("P06", "Sécurité"),
    ("P07", "Militaire"),
    ("P08", "Justice et gouvernance"),
    ("P09", "Intégration World"),
)
STATES = ("validee", "en_cours", "a_faire")
COLUMNS = ["id", "chantier", "etat", "critere", "demonstration"]
LEDGER = Path(__file__).resolve().parents[1] / "docs" / "SUIVI_ITERATIONS.tsv"


def count(source):
    stats = {code: dict(nom=name, total=0, **dict.fromkeys(STATES, 0))
             for code, name in SCOPES}
    seen = set()
    reader = csv.DictReader(source, delimiter="\t")
    if reader.fieldnames != COLUMNS:
        raise ValueError("Colonnes du registre inattendues")
    for row in reader:
        key = row["id"]
        match = re.fullmatch(r"(M0[1-7]|P0[1-9])-([0-9]{2})", key)
        if not match or key in seen or int(match[2]) == 0:
            raise ValueError(f"Identifiant invalide ou dupliqué : {key}")
        seen.add(key)
        code = "M" if match[1].startswith("M") else match[1]
        entry = stats[code]
        state = row["etat"]
        if (row["chantier"] != entry["nom"] or state not in STATES
                or not row["critere"] or not row["demonstration"]
                or (state == "validee" and row["demonstration"] == "-")):
            raise ValueError(f"Ligne incohérente ou preuve manquante : {key}")
        entry[state] += 1
        entry["total"] += 1
    if not all(item["total"] for item in stats.values()):
        raise ValueError("Il manque au moins un chantier")
    keys = ("total", *STATES)
    def total(codes):
        return {key: sum(stats[code][key] for code in codes) for key in keys}
    return {"reference": "v1", "chantiers": stats,
            "socle_plus_p01": total(("M", "P01")), "ensemble": total(stats)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true", help="machine-readable counts")
    options = parser.parse_args()
    with LEDGER.open(encoding="utf-8", newline="") as source:
        report = count(source)
    if options.json:
        print(json.dumps(report, ensure_ascii=False))
        return
    rows = [(f"{code} {counts['nom']}", counts)
            for code, counts in report["chantiers"].items()]
    rows += [("Socle + P01", report["socle_plus_p01"]), ("Ensemble", report["ensemble"])]
    for name, row in rows:
        print(f"{name} : {row['validee']}/{row['total']}"
              f" ({row['en_cours']} en cours, {row['a_faire']} à faire)")


if __name__ == "__main__":
    main()
