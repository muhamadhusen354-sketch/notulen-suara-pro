#!/usr/bin/env python3
"""Pembuat lisensi sekali-klik untuk Notulen Suara Pro (untuk PENJUAL).

Cara pakai: dobel-klik file "Buat Lisensi.bat" di folder ini.
Alat ini memakai private.key yang ada di folder ini (JANGAN dibagikan).
"""
import sys, json
from keygen import load, pub_bytes, make_key, verify_key

LINE = "-" * 56

def tanya(teks):
    return input(teks).strip()

def main():
    print("=" * 56)
    print("   PEMBUAT KODE LISENSI - NOTULEN SUARA PRO")
    print("=" * 56)
    print()

    nama = tanya("1) Nama pembeli, atau perusahaan      : ")
    print()
    print("   ID komputer pembeli: minta pembeli buka aplikasi ->")
    print("   'Pengaturan > Lisensi', lalu kirim tulisan 'ID komputer ini'.")
    print("   (Tekan Enter saja bila lisensi bebas di semua komputer.)")
    mid = tanya("2) ID komputer pembeli                : ")
    print()
    hari_raw = tanya("3) Masa aktif (hari) [0 = selamanya]  : ") or "0"
    print()

    try:
        hari = int(hari_raw)
    except ValueError:
        print("!!! Masa aktif harus berupa angka. Dibatalkan.")
        return

    sk = load()
    kode = make_key(sk, nama, mid, hari, "pro")
    info = verify_key(pub_bytes(sk), kode)

    print(LINE)
    print("KODE LISENSI (kirim ke pembeli):")
    print()
    print("   " + kode)
    print()
    print(LINE)
    masa = "selamanya" if info["exp"] == 0 else f"sampai {info['exp']}"
    tempat = info["machine"] if info["machine"] else "semua komputer"
    print(f"Rincian -> Nama: {info['name'] or '-'} | Berlaku: {tempat} | {masa}")
    print(LINE)

if __name__ == "__main__":
    try:
        main()
    except Exception as e:
        print("ERROR:", e)
    print()
    input("Tekan Enter untuk menutup jendela ini...")
