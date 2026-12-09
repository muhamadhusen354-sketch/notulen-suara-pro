#!/usr/bin/env python3
"""Pembuat lisensi Notulen Suara Pro (Ed25519, offline). Butuh: pip install cryptography

  python keygen.py init                      -> buat pasangan kunci (SEKALI), cetak PUBKEY untuk license.rs
  python keygen.py make --name "PT Maju" --machine ABCD1234EFGH5678 --days 365 --plan pro
  python keygen.py make --name "Budi" --days 0          (tanpa --machine = berlaku di semua PC; --days 0 = selamanya)
  python keygen.py verify KODE                          -> periksa kode lisensi

PRIVATE KEY (private.key) = "mesin pencetak uang". Simpan offline, JANGAN masuk Git / dibagikan.
"""
import argparse, base64, json, sys, time
from pathlib import Path
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey
from cryptography.hazmat.primitives import serialization as S
from cryptography.exceptions import InvalidSignature

KEY = Path(__file__).with_name("private.key")
b64 = lambda b: base64.urlsafe_b64encode(b).rstrip(b"=").decode()
unb64 = lambda s: base64.urlsafe_b64decode(s + "=" * (-len(s) % 4))

def load():
    if not KEY.exists(): sys.exit("private.key belum ada. Jalankan: python keygen.py init")
    return Ed25519PrivateKey.from_private_bytes(bytes.fromhex(KEY.read_text().strip()))

def pub_bytes(sk):
    return sk.public_key().public_bytes(S.Encoding.Raw, S.PublicFormat.Raw)

def make_key(sk, name, machine="", days=0, plan="pro"):
    exp = int(time.time()) + days * 86400 if days > 0 else 0
    payload = json.dumps({"name": name, "machine": machine.strip().upper(), "exp": exp, "plan": plan},
                         separators=(",", ":"), ensure_ascii=False).encode()
    return f"NSP1.{b64(payload)}.{b64(sk.sign(payload))}"

def verify_key(pub_raw, code):
    tag, p, s = code.strip().split(".")
    assert tag == "NSP1"
    Ed25519PublicKey.from_public_bytes(pub_raw).verify(unb64(s), unb64(p))
    return json.loads(unb64(p))

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("init")
    m = sub.add_parser("make"); m.add_argument("--name", required=True); m.add_argument("--machine", default="")
    m.add_argument("--days", type=int, default=0); m.add_argument("--plan", default="pro")
    v = sub.add_parser("verify"); v.add_argument("code")
    a = ap.parse_args()
    if a.cmd == "init":
        if KEY.exists(): sys.exit("private.key sudah ada — tidak ditimpa (menimpa = semua lisensi lama tidak valid).")
        sk = Ed25519PrivateKey.generate()
        KEY.write_text(sk.private_bytes(S.Encoding.Raw, S.PrivateFormat.Raw, S.NoEncryption()).hex())
        print("private.key dibuat. SIMPAN OFFLINE.\nTempel baris ini ke src-tauri/src/license.rs:\n")
        print("const PUBKEY: [u8; 32] = [" + ", ".join(f"0x{x:02x}" for x in pub_bytes(sk)) + "];")
    elif a.cmd == "make":
        print(make_key(load(), a.name, a.machine, a.days, a.plan))
    else:
        print(json.dumps(verify_key(pub_bytes(load()), a.code), indent=2, ensure_ascii=False))
